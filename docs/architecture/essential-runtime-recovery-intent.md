# R04.2 — local runtime recovery intent

## Controller binding

The trusted native owner calls `RuntimeJournal::begin_job` with the shared
`TaskController` before creating a scope or starting a child. Fresh admission,
authorization and a new random nonce are required for every attempt, including
an explicit resume after a clean pause. The owner must acquire the private
journal and verify admission independently. No renderer or provider supplies
these values.

The controller reserves the local slot. SQLite commits the intent before the
job can enter Starting. A cancellation or pause before admission can release
the reservation. In that case the caller receives no job and the function
clears only its own unused intent. No other code has received its backend
ticket and no workload may have started. The caller must observe subsequent
cancellation and repeat all required live checks before each side effect.

The supervisor rechecks the journal instance, generation, attempt and job
kind under a short SQLite writer reservation for admission, phase reads,
running reports, progress and completion. An unavailable or replaced intent
latches recovery. The reservation spans one in-memory controller operation.
It never covers a workload, independent safety sampling or teardown. A phase
read is a point-in-time check and grants no right to start a process. Fault
and ownership-loss reports bypass SQLite so that stopping can proceed even
when another connection holds the writer lock.

The returned handle keeps both tickets private. Work completion, pause,
cancellation and faults initiate draining. Only the independent owner can
confirm teardown. The journal must commit the exact cleanup before the
controller releases the slot. A failed cleanup, ownership loss or abandoned
job leaves the controller blocked for recovery. A newly opened connection
refuses another attempt while an intent remains pending. Resolving a stale
intent still requires independent ownership and cleanup evidence.

On Linux the independent supervisor can bind one empty delegated scope
to an attempt in Starting with `prepare_linux_scope`. It must supply
separate approval, the already owned parent descriptor, reviewed budget,
deadlines and cancellation signal. Preparation checks the durable attempt
on both sides of setup. The owner can borrow a prepared leaf for readback
only while Starting or Running. An uncertain setup latches recovery and
any retained cleanup-only handle cannot supply readback evidence.
An ordinary start failure checks the current phase and begins draining
under one controller lock. A prior stop retains its reason. Actual cleanup
faults and ownership loss still take precedence. If reporting a setup
failure also fails, the caller receives both errors.

If cancellation won during successful setup, the owner retains the
prepared leaf for cleanup and reports cancellation. A failed child
observation remains the primary error even if the deadline expired or
cancellation arrived during the read. A concurrent reporting error
is retained alongside it.

When creation succeeded but opening or identifying the leaf failed,
there is no verified cleanup handle. The job deliberately remains
blocked for independent recovery. Reopening an unverified name or
removing a guessed entry would violate owned-only cleanup. Only the
later configuration failures with established identity can supply
a cleanup-only handle.

The independent supervisor hands off exactly one directly spawned child
using `retain_child`, including when cancellation races with the handoff.
It must be the sole waiter. A rejected second handle remains the caller's
responsibility. A retained child or a prepared scope rules out a generic
running event. After separate safety, readiness and placement checks,
`report_linux_running` verifies that the retained child alone occupies
the exact leaf with the approved limits. This sample cannot demonstrate
continuous containment or replace the independent monitor.

Call `stop_child` with a separate cleanup deadline before removing the
leaf. It checks the direct child handle, requests termination if still
live and polls for observed exit. It takes no PID and waits for neither
SQLite nor controller state before stopping. An unconfirmed or late
exit latches recovery, including after a subsequent successful reap.
If the ownership-loss report fails too, `ChildUnconfirmedReport`
preserves the unconfirmed exit and the controller failure.
Dropping the job makes a bounded last attempt without clearing intent.
No other process or descendant can be terminated through this interface.

After reaping, call `remove_empty_linux_scope` before `finish`. Removal
uses the original retained descriptors, verifies the empty leaf and
does not require a responsive journal. Removal failure keeps the handles
for an independent cleanup attempt. Premature finalization consumes the
job and blocks reuse. Removal alone cannot clear the durable intent or
prove child teardown. No renderer path, delegation creation, placement,
process launch or global controller change is provided.

The process regression terminates a disposable test owner between work
completion and cleanup, then checks a fresh controller on the reopened
database. The test starts no runtime or model. Production path acquisition,
guarded workload admission, suspension, power loss and physical durability
remain separate requirements.

## Connecting the Linux CPU monitor

The independent supervisor can use `begin_linux_cpu_watch` while the
attempt is starting and its prepared scope is empty. This consumes the
reviewed CPU plan, checks the identity-bound allocation and acquires the
baseline using the retained scope and scratch directory. The observation
grants no launch authority. The supervisor must separately establish
immutable inputs, placement, readiness and all remaining admission gates.

Hand the independent owner's single direct child to `CpuStart::retain_child`
immediately after placement, including when a stop raced with handoff.
The returned poller exclusively borrows that child. Use `Sample` during
startup and between events. Supply `Ready` only after independent readiness,
then measured progress and completion. Each update samples the same scope,
child and host before checking the durable attempt and reporting the event.
No sample runs under a journal transaction. The freshness window starts
before the empty-scope check or each running poll. The supervisor uses
the earlier of sample expiry and the attempt deadline after acquiring
the SQLite reservation and again under the controller lock. A monitoring
gap before completion initiates draining without successful completion.
The completion decision is
taken at the checked controller transition. A commit failure latches recovery.

The supervisor must schedule timely polls and stop on any error. Dropping
the poller while active initiates draining. After dropping it, stop and
reap the retained child and remove the verified empty scope as above.
The poller cannot interrupt stalled kernel operations or guarantee its own
scheduling. It provides no process creation, migration, UI command or
qualification evidence. The journal and controller tests inject synthetic
sample outcomes. Actual delegated execution remains unverified.

## Journal contract and original fixture evidence

One separate app-private SQLite database holds a single local recovery intent. This is not the scientific profile/experiment DB, model staging/publication journal, a device ID, process locator or remote record. The caller provides an already opened exclusive private database connection and independently establishes durable file/directory ownership. No path acquisition, arbitrary database selection, model/incumbent change, transmission or production wiring. The existing pinned rusqlite dependency is reused; no package or lock changes.

On explicitly verified first use only, initialize the exact AURJ v1 schema and one clean row. An existing, missing, malformed, attached, memory, unsupported-schema or unsafe-journal-mode database must not be reset or treated as clean. On restart use an existing connection opened without CREATE; never fall back to initialization. Require rollback journal DELETE and per-connection synchronous FULL, short busy timeout and bounded SQLite progress handler. Actual power-loss persistence also depends on the underlying filesystem, durable parent entry and native acquisition; no physical durability guarantee is claimed.

Each operation requires successful installation of its SQLite progress handler before starting its transaction. Installation failure returns unavailable and leaves restart blocked. SQLite checks the monotonic deadline at VM instruction intervals. This mechanism cannot interrupt an in-flight filesystem call. A software regression interrupts a write with an expired deadline and verifies that the pending intent still blocks restart until cleanup is confirmed.

Before any actual owned-scope creation or process start, a future trusted supervisor must first commit one dirty intent. Store only generation, per-attempt local random nonce and job kind. No PID, command, port, path, guard token, user prompt or permanent device/user identity. A dirty state means an owned workload MAY exist; never automatically resume or admit another workload. Transactions use an immediate write lock and exact generation/attempt CAS. New attempts refuse dirty/unavailable/corrupt state. A clean record permits only a new independent admission decision, not a launch.

Recovery can obtain the exact local correlation ticket only after explicit native authorization; the ticket does not prove process or scope ownership or authorize signaling, attaching or deleting anything. Independently verified cleanup of the exact attempt is required before clearing the intent. The in-memory ticket also binds to the exact open journal instance; foreign-database or old-open tickets refuse even if fixture nonces and generations collide. A reopened journal needs a newly obtained explicit recovery ticket. Unknown cleanup and stale/cross-attempt tickets refuse. A verified clean record does not establish model/runtime compatibility, safe thermal state or a qualified incumbent; those remain separate. The future R04.2 native coordinator must bind actual identity/cleanup evidence and durable first-use policy, stale-worker/suspend/port recovery and the R04.1 controller recovery latch. No automatic unsafe restart. R02.3/R04.1 are still incomplete.

Seven ordinary temporary-database software tests exercise committed intent after reopen, no automatic restart, independent connection conflict, stale ticket refusal, explicit first-use vs existing journal, malformed state, overflow, uncommitted transaction rollback, unavailable/unsafe schema and attached DB refusal. Dropping an uncommitted transaction is not physical power-loss testing. No actual process, model, cgroup or workload. This is a separate reviewable interface/fixture slice under WORKFLOW.md, not complete R04.2 acceptance.
