# M04.3 — Complete staged manifest set (software-only interface)

This independent preflight slice precedes atomic publication and does not activate it. A staged artifact now retains the existing complete authorized transfer-plan hash on both normal completion and pending-byte recovery. An exact set must contain one part per canonical manifest entry, with the same plan and exact spec, independent of arrival order. Reject missing/duplicate/foreign-plan parts before reading. Re-read the full SHA-256 of every retained original open file using the existing bounded staging readback, verify size and transient stamps before/after each read and across the set, honor cancellation/deadline, and restore file positions. No pathname is opened, no model bytes are installed, no file is renamed/deleted, and no scientific identity or qualified execution is inferred. The set retains the original handles and canonical order for later native integration.

## Native publication after complete-set verification

On Linux and macOS, the trusted native owner can call
`JournaledQuarantine::publication_step` with a freshly approved whole plan,
an explicit step and authorization. The private root is under application
control. This API has no path, URL, renderer command or activation argument.
Each step takes a nonblocking exclusive directory lock. New stages take
a shared lock during creation and reject an existing pending or installed
directory for the plan. All parts stay individually locked through the
ordered GGUF check, both staging journal snapshots and the operation.

1. `Prepare` requires all original stages, verifies the storage reserve and
   persists a separate AUMP intent for the plan and observed model key.
2. `Rename` gathers verified files into a private, same-filesystem pending
   directory using generated GGUF names. Each move and the final directory
   rename require kernel no-replace semantics and directory synchronization.
   A retry after interruption accepts each part in exactly one of its two
   expected locations. An incomplete gather cannot become visible as installed.
3. `Record` reacquires the destination and checks all bytes, topology, journal
   state, sole location and exact membership before the generation-checked
   commit. A successful rename alone leaves the intent pending.
4. `Inspect` repeats observation and reconciliation. Only
   `RecordedAndObserved` indicates a currently verified installation.
   Any error, cancellation or ambiguous state requires fresh inspection.
   The owner never rolls back a rename by deleting or overwriting data.

The existing full budget requirement still applies. These locks coordinate
cooperating owners and do not sandbox a hostile same-user process or filesystem.
The software probes use synthetic files and interrupted step boundaries.
Physical power-loss durability, Windows publication, approved live transfer,
rights review and inference remain separate gates.

## Linux desktop copy of a selected local model

The existing native GGUF dialog defaults to cancellation. Inspection alone
cannot copy a file. The separate copy action previews the total, asks for
permission and keeps the originals. The app opens read-only descriptors
from the retained selection and checks ordered topology and hashes before
writing model data. A mismatch with a supplied digest prevents copying.
No renderer command can specify a source, destination, manifest or decision.

The local plan uses a distinct digest domain and canonical generated names.
It has no provider or revision and cannot form an HTTP request. Repeating
the selection from another path with identical ordered bytes rechecks the
existing private copy. It does not merge the ownership of the original
and the new files. No licence, model quality or execution claim follows.

The private model library has its own directory beside the WebView data.
It refuses aliases, unsafe owners and group-writable parents without
changing permissions. One importer at a time accounts for the complete
model and other staged or installed payloads against the saved GiB limit.
The filesystem must still have space for a whole copy plus a 2 GiB floor,
even on resume. This is conservative and does not reserve physical blocks.
Exact interrupted prefixes resume under lock. A complete pending file
requires fresh readback. Ordinary copy permission never allows truncation.
For each incomplete part with excess bytes, the Linux app holds the
verified prefix and locked file while a separate native dialog shows the
part number, retained length and number of bytes to recopy. Refusal is
the default. A fresh approval applies only to that preview. The worker
rechecks capacity, identity, journal generation, prefix, deadline and
cancellation before truncating the private tail. No original file may
be the repair target. The original copy deadline includes decision time.
Repeating a copy
can continue a pending directory move or record a verified destination.
The current interface does not remove models or start inference.

An interruption before the first SQLite schema commit can leave a
zero-byte private database. On a freshly approved copy, only a verified
empty file without sidecars can take the existing initialization path.
An orphan stage must itself be empty. Publication still requires all
verified stages and a separate prepare step. No nonempty database is
reset and inspection alone cannot initialize a journal.

## Reopening a private copy

The Linux picker offers saved copies only before a path, checksum or part
has been supplied. It reads private directory metadata on request. The
bounded list shows local positions, sizes and file counts. Positions are
temporary and confer no authority. The native picker builds ordered paths
only from canonical names inside the dedicated store. It never uses an
external source path or exports a stored name or identifier to the WebView.

The picker holds the private directories open and checks the selected
files against their in-memory metadata before reading content. It rejects
aliases, replacement directories, changed files and mismatched handles.
After separate confirmation the app hashes the selected files, rebuilds
the local plan and checks its digest against the selected directory. It
binds the open descriptors to that directory before and after the locked
publication inspection. Only a recorded, freshly observed complete set
can return inspection details or proceed to historical comparison.
The saved storage budget, charges for other models and conservative
free space requirement still apply under the same store lock. Inspection
cannot repair a pending publication, create a second copy, load a runtime
or authorize inference. The software probe removes its own disposable
external sources before opening the two saved parts.
