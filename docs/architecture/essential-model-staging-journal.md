# Essential C8 — local model staging journal

## Transferring an approved model into quarantine

The Linux and macOS blocking worker `download_set` consumes one authorized
manifest and a separate affirmative decision. The caller must supply one
action per part in canonical order. A count mismatch fails before any file
is created. `Fresh` creates an exclusive new part. `Resume` requires an
exact, locked pending prefix. `ReuseVerified` performs full local readback
without a request. None falls back to another action. A later refusal
leaves earlier committed parts available for explicit recovery.

The same deadline and cancellation flag cover the whole operation.
Reported stops during acquisition, readback and ordered observation
use the same transfer cancellation and deadline outcomes as transport.
An observed integrity failure remains a verification error even if the
caller requests cancellation concurrently.
Progress counts bytes across parts, including retained prefixes. Even a
full count can precede failure of a digest, topology or journal check.
Only success returns the ordered observation and all locked handles.
The existing per-part HTTP policy, write gates and complete-set snapshot
checks apply. The worker does not approve provider access, decide usage
rights, register a model or authorize execution. The software probe serves
the same synthetic GGUF pair as the desktop selection probe over loopback
TLS and checks that only the missing suffix is requested after restart.

## Reopening completed bytes after interruption

Use `JournaledQuarantine::reopen_verified` on Linux and macOS with a new
ticket for the exact approved plan and artifact. The native caller retains
the same whole-model budget requirement. Reopening checks the live storage
reserve before and after readback. The existing private file must be locked
exclusively and its entry must already be in the verified state. A matching
record alone cannot substitute for a full digest and length check.

The adapter checks the journal database identity and generation again and
verifies that the file is still the same owned entry. It returns the locked
handle at offset zero. No transfer or generation renewal occurs. Missing,
discarded and pending records refuse this operation. The distinct
`recover_complete` path may still repair a pending commit after verifying
the original prefix and all bytes. It checks the reserve before readback,
before claiming the pending generation and again before returning the
handle. A refusal after commit requires a fresh inspection of the journal.

For a complete restart use `JournaledQuarantine::observe_verified_set`.
It consumes a freshly authorized plan and requires explicit observation
approval. It locks every existing part in manifest order before reading
the journal. One SQLite transaction checks all keys against the same
snapshot. A missing, pending, discarded, duplicated or foreign-plan part
fails the set. The shared ordered GGUF observer validates topology, lengths
and digests directly on copies of the retained handles. This avoids an
additional full hash pass per part. A second short transaction must match
every entry and generation. No transaction spans model reading.

Only complete-set recovery returns `VerifiedSetError`. Its binding case
preserves the original ownership, journal and recovery failures. Its
observation case retains the specific ordered GGUF error. Existing
single-artifact callers can still exhaustively match `BindingError`.

The adapter checks file stamps, owned entries, database identity and the
live reserve again. Failure releases all locks. Success retains the original
locked handles at offset zero. The locks coordinate cooperating owners.
The observation cannot guarantee immutability or authorize installation,
loading or publication. A publisher must repeat current ownership and
journal checks before any mutation.

Status: separate app-owned SQLite journal foundation, not a scientific data store, installation database, file lock or runtime authorization. Use a fixed private app data directory verified by the native caller; never accept renderer paths, reuse the research database or preferences database, or create directories implicitly.

The schema is identified by application ID AUMJ and version 1. Unknown or nonempty unrelated schemas are rejected; reads do not create a database. Rows contain only a local versioned manifest digest, expected artifact digest and byte count, generation, pending/verified-bytes/discarded state and optional prefix checkpoint. No raw file paths, provider credentials, device IDs, prompts, behavior or research results. A manifest identity producer must bind the exact canonical ordered pinned manifest before using this journal; this slice accepts the already derived key and does not invent a second identity contract.

Fresh approval is required to begin or resume. An existing row is never overwritten by begin. Resume matches independently observed exclusive file prefix length/digest exactly and acquires a new compare-and-swap generation; stale journal sessions cannot update the record. Checkpoint progress must strictly increase and remain below expected size, with one exception: `Session::rewind` resets the current writer's checkpoint to empty under a new generation, before an approved discard truncates the whole stage; caller must first synchronize the file and verify its prefix. A crash can leave file bytes beyond the last durable checkpoint: fail closed until an independently authorized owned-file recovery reconciles them. Verified-bytes requires exact expected size/digest after C7 read-back. It does not mark a model installed. Discard requires fresh approval and exact current generation, only updates the journal, and never deletes or truncates files. SQLite extra synchronous mode (each commit also syncs the directory) and transactional initialization/resume are used; no claim of adversarial filesystem sandbox or cross-platform crash-proof publication. Generation guards journal writes only, not physical file ownership or live worker exclusion.

The low-level `resume` call renews the currently matching prefix. Callers with an observed entry use `resume_entry` to compare its generation and checkpoint together in the immediate transaction. A renewed generation invalidates a previous recovery decision even if the offset and digest match. A live session checks both fields, including a null digest at offset zero, in the conditional checkpoint and final verification updates.

The [Unix owner](essential-model-quarantine.md#journal-adapter-continuation) holds the independent file lock. It also uses `while_current` to exclude journal writers for one local mutation after input becomes available. File bytes cannot be rolled back by SQLite. After a partial write, crash or failed transaction the last verified prefix is authoritative and uncommitted tails still require explicit recovery.

Synthetic regression tests cover declined approval, durable reopen, exact resume, stale sessions, digest drift, concurrent renewal, duplicate begin, state transitions, non-destructive discard and wrong-schema refusal. The schema remains at version 1. No model downloads or physical power-failure tests are involved.
