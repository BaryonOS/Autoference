# R02.2 — fresh empty delegated Linux cgroup preparation

Status: inactive native integration API plus unprivileged descriptor/fault-injection software fixtures. No actual cgroup creation on CI or user hardware, workload launch, process migration, production activation or physical acceptance.

The trusted independent supervisor must first establish a narrowly scoped, exclusively managed, local cgroup-v2 delegation with explicit authorization. A scope name is generated internally from a full 32-byte Linux getrandom(NONBLOCK) kernel CSPRNG read; unavailable/short/zero output refuses, with no predictable fallback. The API accepts a retained directory descriptor, never a path from inventory, UI or a provider. It refuses root, wrong filesystem/owner, group/other writable parent, populated/frozen/non-domain parent, existing descendants and missing required already-enabled CPU/cpuset/memory/pids controllers. It never writes the parent's subtree_control or any parent setting. This conservative initial requirement may abstain on otherwise legitimate delegation arrangements; do not broaden without review.

One fixed-prefix, kernel-random child name is created with mkdirat under the retained parent. Collision refuses without touching the old entry. openat2 is confined to the same mount and refuses symlinks/magic links. Both descriptors are retained and named-entry identity is verified before operations. Every write is to a fixed field in the new empty domain leaf only: zero memory.swap.max, finite memory.max, zero cpu.max.burst, finite cpu.max, exact requested cpuset.cpus, finite pids.max. The leaf must have no tasks, descendants or enabled subtree controllers. Effective memory nodes must be nonempty; existing CgroupReader compares effective CPU placement and exact finite readbacks. Limits are not considered configured merely because a write succeeded. H/R preflight, actual membership, independent watchdog and qualified model/runtime admission remain separate; no process can be started by this API.

Any error or cancellation stops further writes and attempts removal of the exact newly owned empty leaf using a separate trusted cleanup deadline. Removal is nonrecursive and requires identity, emptiness and no descendant evidence. No signals or migration; failed/unverified cleanup becomes RecoveryRequired, with a retained cleanup-only handle when identity was established. Failed setup cannot expose the successful observation API. If creation succeeded but opening/identity failed, do not guess ownership or delete by name. Dropping a handle is not proof of cleanup. The caller must block unsafe future work after unresolved recovery. A successful rmdir is followed by checking absence through the retained parent; no replacement entry is deleted. This is not a crash-durable recovery journal.

Important boundaries: mkdirat does not return the new directory fd atomically; the caller must maintain exclusive control over the delegation, including protection against same-UID writers. Name/inode checks do not defend against an adversarial writer between check and use. Filesystem ownership and explicit caller decision do not themselves establish delegation or authority. No claim of kernel-atomic snapshots, hard I/O timeout or complete descendant containment. Independent external deadlines, actual membership, execution/escape boundaries and teardown remain necessary. The API refuses root and does not escalate privileges or change global settings. No persistent third-party OS policy.

Seven Linux software tests exercise exact typed settings and bounded kernel-generated name and entropy-failure refusal, controller/empty-state refusal, descriptor-relative creation and substituted-name detection in ordinary temporary directories, actual descriptor-relative nonrecursive removal and replacement/nonempty refusal, public refusal of an ordinary directory/unauthorized request, injected failure of each write and cleanup failure, cancellation/expiry/nonempty/readback failure. Only private helpers touch ordinary fixture directories; tests never mutate a cgroup filesystem. Existing rustix 1.1.6 process/rand feature requirements are added to core; no new package versions. The initial fixture hard-coded nonce findings are addressed by removing the caller nonce boundary and using real kernel-generated names, not suppressing CodeQL. Require exact-head CI including applicable packaging/collective verification because of manifest change.

Kernel ABI references: [Linux cgroup v2](https://docs.kernel.org/admin-guide/cgroup-v2.html) and [rustix filesystem APIs](https://docs.rs/rustix/1.1.6/rustix/fs/index.html). Existing Python guard unchanged. R02.2 remains in progress until actual H resource evidence and independent owned enforcement/membership/cleanup are established; R02.4 requires separate physical authorization.

## Membership integration

After protected merge #172 (`9b2429d12c1d8678a5fd9966894460addda4a2c3`), both parent validation and every leaf emptiness check use the shared retained descriptor membership reader (`cgroup.procs`, `cgroup.stat`). Final configured readback uses `observe_empty_leaf`, bracketing the limits with membership observations. The preparation fixture also refuses a conflicting nonempty process list or dying descendant even when the other empty-state fields claim zero. These observations do not establish atomic ownership, containment or actual workload admission.

The prepared handle retains the configured budget. Empty readback rejects
a different budget, including a different reserved CPU set of equal size.
The reserve set stays local and does not establish physical isolation.
Running readback uses that original budget and the
independent supervisor's direct child handle. It checks the retained parent
and named leaf before and after the membership and limit checks. It also
rechecks child liveness before returning. The supervisor must remain the
sole waiter in the same PID namespace. No caller-supplied PID or path is accepted.

Both observations compare the configured `cpuset.cpus` to the exact
allowed set before and after the existing effective CPU check. An empty
inherited request or an extra offline CPU fails even if the kernel currently
grants exactly the requested CPUs. See the [cgroup v2 cpuset interface](https://docs.kernel.org/admin-guide/cgroup-v2.html#cpuset-interface-files).
Both observations require an empty subtree controller set and the same
nonempty effective memory node set on either side of the limit readback.
These are separate observations. They cannot rule out temporary changes
between reads or guarantee stability across monitoring intervals. The
adapter neither attaches nor signals a process. Workload placement,
independent enforcement and physical validation remain open.

## Descendant ceiling

The first fixed write sets `cgroup.max.descendants` to zero on the new leaf. The kernel uses this ceiling to reject creation of a descendant cgroup. The capability is required for this preparation path. If the file is absent, setup returns `DescendantCeilingUnavailable` and enters exact nonrecursive rollback before applying the other settings. The leaf-specific readback requires a finite zero before and after the existing limits comparison. A zero count of current descendants still needs the separate `cgroup.stat` observation. The caller must protect the ceiling and directory against other writers throughout delegation. Rollback must work even when this first write never took effect, and a replacement or nonempty directory is retained for recovery. The bound governs subgroup creation, while process membership, migration prevention and reaping remain separate obligations. [Linux cgroup v2 ABI](https://docs.kernel.org/admin-guide/cgroup-v2.html).
