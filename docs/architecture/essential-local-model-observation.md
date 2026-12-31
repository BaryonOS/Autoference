# Essential C5 — authorized local model observation

The portable Rust observer reads explicitly authorized, ordered, already open file handles. Linux connects the native picker described below. An observation conveys no assurance of immutability, authenticity, qualification or admission.

The consumer-side caller must acquire approved local regular files using a reviewed native selection/snapshot mechanism, outside renderer authority, and schedule I/O off the UI thread. The selection consumes handles and a user-authorized aggregate byte budget. The observer uses the same handles for C3 inspection and the existing scientific ordered SHA-256 identity. No path is reopened or returned. Ordinary file size and timestamp (including Unix ctime) checks cover the interval before inspection, between stages and after hashing. These checks are not protection against all hostile mutation. Cancellation and deadlines are cooperative, including checks within the parser; blocking OS I/O cannot be interrupted.

For a split model the caller supplies files in canonical order; require the declared zero-based shard number and count to match, require the first shard's declared total tensor count, reject contradictory counts, duplicate tensor names and inconsistent reported architecture, version, context and block count. Unknown optional metadata is not inferred. Cap the entire selection at 128 shards, 200,000 tensors and 16 MiB retained tensor name bytes, in addition to C3 per-file bounds. The output excludes transient tensor names, file timestamps and paths. It reports observed content identity and structural declarations only; it is not complete architecture-specific metadata, layer topology, model quality, safety or provenance verification. The independent Python engine remains unchanged.

Six synthetic regression tests cover single/multi-shard independent Python hashlib vectors, ordering, missing shards, duplicate names, inconsistent metadata, incomplete declared tensors, authorization, byte budget, cancellation/deadline and ordinary mutation checks. The core now references the existing local contracts crate; the two committed locks add that path dependency edge and the previously absent local contracts package entry in the Tauri graph, without changing registry dependencies or versions. Locked CI must validate both graphs. No physical inference, network access or model download is involved.

The [pinned gguf-split writer](https://github.com/ggml-org/llama.cpp/blob/aace1f59402c58ada651eb08b736b2edaac597d0/tools/gguf-split/gguf-split.cpp#L225-L232) copies model metadata to part zero. A later part without its own architecture must contain exactly the three split fields. Only an ordered selection can supply the architecture from part zero. The observer still requires tensors in every part, including the first. A synthetic pair exercises both Python and Rust readers against the same ordered digest. Full metadata parity, snapshot acquisition, identity re-verification, qualification and advisor integration remain open.

## Local AI ordered file inspection on Linux

`inspect_selected_gguf` accepts a language flag. The main WebView cannot
supply a path, descriptor, byte budget or consent. A modal GTK entry accepts
one full local path at a time. For a split model the user selects **Add next
part** between parts and **Continue** after the last part. Each of the 1–128
paths must be entered explicitly. The picker never derives sibling paths.
Repeated file identities are refused. A separate confirmation defaults to
cancellation and displays the number and total bytes of held files. This avoids directory
enumeration and recent-file lists. A discarded GTK browser experiment started
volume discovery in a disposable session. The application uses no such browser.

Acquisition uses the existing locked rustix and [Linux openat2](https://man7.org/linux/man-pages/man2/openat2.2.html)
with [O_PATH](https://man7.org/linux/man-pages/man2/open.2.html). It rejects
relative paths, parent traversal, symbolic and magic links, empty files, special
files, multiple hard links and unknown filesystems. Only ext2/3/4, Btrfs, XFS
and tmpfs [filesystem types](https://man7.org/linux/man-pages/man2/statfs.2.html)
are accepted. A cached lookup can reach a separate local mount. A cache miss
can retry only beneath a checked local root without crossing a mount. Unsupported
kernels, mount layouts and cold entries on separate mounts can refuse selection.
This asymmetry keeps a cached, checked local volume usable without permitting
an uncached lookup to wake a remote mount. Neither route follows links.
Filesystem type does not establish physical storage location or provenance.

After confirmation the worker reopens only held descriptors through
procfs, checks file identity, length and timestamps and consumes the existing
one-use selection in the approved order. The stamps from the confirmation
also bind the start of observation. The same split numbering, aggregate
tensor and metadata checks described above apply. A single five-minute
cooperative deadline and cancellation cover
structural parsing and hashing. An outstanding kernel operation may still
block. At most one dialog sequence or worker is active. The renderer receives
only GGUF version, file count, total bytes, tensor count, declared context, the reference
minimum and its comparison, optional reference cache and peak estimates,
CPU memory shortfall and pressure flags, a checksum match flag and negative authority
flags. The context comparison
uses the same Rust filter as the reviewed CPU plan. A missing or zero
[context declaration](https://github.com/ggml-org/ggml/blob/master/docs/gguf.md)
is unknown. A positive value below 524,288 tokens fails the v6 planning
filter. Larger or equal declarations do not establish allocation or occupancy.
The WebView discards contradictory reports and integers it cannot represent
exactly. Refresh, replacement and cancellation clear earlier details. A cancel
received before the progress dialog closes suppresses the report even when
the worker has just finished. It makes no claim that an in-flight read stopped.

For dense `llama` declarations with sufficient context, the native reader
can also project `reference_q8_kv_bytes` from the same authorized observation.
It accepts scalar unsigned 32-bit embedding and attention dimensions, positive
bounded block count, evenly grouped heads and integral embedding width per
head. Absent KV head counts use the query count. Absent key or value widths
use that per-head width. Explicit widths are handled independently.
The [existing geometry calculation](../../native/core/src/hardware/allocation.rs)
rounds each key and value row to Q8_0 blocks separately at exactly 524,288
tokens. The estimate excludes weights, workspace and backend overhead.
It gives no occupancy, capacity, quality or admission evidence.

The separate `reference_cpu_peak_bytes` estimates single-slot CPU RAM using
the [Python reference](../../catalog.py) for Q8_0, Flash Attention on, batch
256 and microbatch 64. Use all approved file bytes and the full KV estimate
with their 12 percent allowances, generic host scratch and 2 GiB overhead.
Retain the reference operation order and integer truncation. No repack,
speculative decoding, accelerator staging or recurrent state is assumed.
The [shared vectors](../../tests/test_h03_weight_workspace_vectors.py)
also cover the separate F16 CPU projection with Flash Attention off.

The Linux confirmation includes one check of available RAM and aggregate
memory and I/O pressure. Only after a
successful inspection with a representable estimate and no checksum mismatch,
the native worker opens the fixed procfs reports through a retained
directory descriptor. It rejects symlinks, mount crossings below that
descriptor, oversized reads and malformed or incomplete reports. The probe
has a one-second wait budget within the inspection deadline. A blocked kernel
read retains its single worker slot. Busy, late or unavailable data yield
an unknown comparison.

The optional `cpu_cache_shortfall` field compares the estimate to
`MemAvailable` after the CPU reference reserve (the larger of 8 GiB or
15 percent of total RAM rounded up to whole bytes; below 32 GiB of RAM a
quarter of it instead of 8 GiB). Equality also reports
a shortfall because no space remains for other allocations. False only
describes the cache at inspection time. It cannot establish process limits,
weight or workspace requirements, other devices, or safe admission.
The WebView receives no raw capacity, and the observation is never persisted.
The optional `cpu_peak_shortfall` and the CPU candidate comparison use
the [reference planning limit](../../catalog.py) of 91 percent of the
remaining bytes after the applicable reserve. Round down with exact integer
arithmetic so a floating-point boundary cannot increase the limit.
The flag is true when the estimated peak exceeds this budget. The shared
vectors cover equality and a one-byte reduction. This screen uses the
largest possible host allowance. A delegated cgroup may have a lower
ceiling. Actual process limits, runtime availability and allocator behavior
still need independent verification.

The optional `cpu_pressure_exceeded` compares the Linux ten-second averages
to the existing [CPU safety policy](../../native/core/src/supervision/linux_limits.rs).
Memory stalls affecting some tasks above 5%, full memory stalls above 0.5%
or full I/O stalls above 15% exceed the limits. Equality stays within them.
Both pressure reports must be fresh and complete. A missing, invalid or
stale pressure reading yields unknown independently of the RAM comparison.
Cancellation or an expired deadline discards the whole sample. The UI shows
the comparison at inspection time only. Admission still needs fresh
independently supervised measurements, including temperature and swap.

Unsupported attention fields, non-scalar dimensions, recognized hybrid or
expert layouts, numeric overflow, unsafe presentation integers and later
parts with additional model metadata suppress the estimate. The ordered
split case accepts only the writer's three split fields on later parts.
The [Python parity tests](../../tests/test_h03_generic_kv_vectors.py)
cover the synthetic scalar examples. This limited projection does not
validate tensor semantics or establish support for all Llama variants.

The [CPU preflight](../../native/core/src/advisor/preflight.rs) checks
the same declaration against the plan's own Q8_0 or F16 precision while
consuming the approved descriptors. After matching the model digest,
runtime digest and configuration, it rejects a proposed total host budget
that cannot exceed the estimated cache alone or falls below the projected
peak for the actual batch and microbatch. Before applying the 91 percent
planning limit, the advisor uses the same reserve as the CPU guard.
It retains at least 8 GiB (below 32 GiB of RAM a quarter of it), 15 percent of total RAM rounded up, or the
requested minimum, whichever is greatest. A caller may shorten the
five-second freshness window for RAM and thread observations. Older
values cannot establish available capacity. This is a rejection test.
It supplies no missing allocation, calibration or safety evidence. If
geometry is unavailable a known resource shortfall remains reportable, but
an apparent fit yields unknown capacity. Only separate, independently verified admission may allow
execution.

The native dialog optionally accepts an expected SHA-256 per file. Supply
exactly 64 ASCII hexadecimal characters for every part or leave all blank.
Malformed or missing entries stay in the native dialog for correction.
The first part determines whether the following parts require a checksum.
Cancel discards all choices.
The comparison uses the ordered per-file hashes from the same observation.
The model identity digest covers the sequence of hashes and is unsuitable
for this comparison, including for one file. A mismatch returns only a fixed
error. A true `checksums_matched` means the
bytes read matched all supplied values. A false or absent flag gives no
such assurance. A match cannot establish the source of the supplied values.
The app saves no model bytes, model digest or header text. After a confirmed
check it remembers where the model is, in its private folder on this computer,
until another model is checked or the person selects **Forget these choices**.
Neither a match nor reported context authenticates the model, reserves resources
or permits execution.
Test only with generated files on the isolated software desktop.

## Linux custom folder and runtime checks

The Local AI page has separate actions for a model folder and a runtime file.
Both use the same local-only native path entry as GGUF inspection, with a button beside it that opens the file window of the system. The native
dialog identifies the requested operation. Cancel is the default. Only an
explicit Inspect action opens a path-only handle with the same filesystem
and link restrictions. No user path crosses the WebView boundary.

- A model folder must be a directory other than the filesystem root.
  `AuthorizedModelRoot` counts direct regular GGUF entries. It checks at most
  2,048 entries plus a truncation check, skips links and subfolders, and
  returns only the count and omission flags. Concurrent changes may affect
  the count. No content is opened and the count does not identify models.
- A runtime must have a basename from the existing desktop discovery table,
  for example `llama-server` or `llama-cli`. `AuthorizedRuntimeFile` checks a
  nonempty, singly linked regular file. It reports the matching runtime family
  and whether any Unix execute bit was set. Without an expected checksum
  the contents remain unread. No inspection starts the file.

The optional runtime SHA-256 field is local to the native dialog.
Entering 64 hexadecimal digits and choosing Inspect requests a single
comparison. The worker reopens only the retained regular file descriptor,
checks ordinary mutation stamps, and compares the raw file SHA-256 using
the same file identity contract as the reference adapter. It refuses files
over 1 GiB. Cancellation or the 30-second cooperative deadline suppresses
the result. Neither preempts a blocking kernel call.

Only a successful comparison adds `checksum_matched: true` to the hint.
A mismatch discards the hint and returns a fixed error. A supplied hash
can itself be untrusted. A match does not establish a reviewed runtime
pin, source authenticity, dependencies, compatibility or launch permission.

The shared native inspection slot covers selection and the worker. The core
refuses stale hints at projection. Presentation expires a returned snapshot
after 30 seconds in the active view and clears it on a new selection or device
refresh. A suspended view may delay timer delivery. There is no persistent
registration, automatic rescan, upload, recommendation or execution use.
