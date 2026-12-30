# ADR-009 — Runtime trust: closure identity and four trust states

- **Date:** 2026-12-17.
- **Status:** Implements the project owner's decision that Autoference enforces runtime trust itself before it executes any external inference binary. Software design and tests only; no physical run of a real runtime under this gate yet.
- **Scope:** R04 runtime trust in the existing launch chain (ADR-007, ADR-008).

## Decision

Before any external inference runtime is executed, Autoference binds the runtime to a content identity and requires a recorded trust decision for that identity. The mechanism is backend-neutral and works offline. It does not shell out, download anything or need a paid signing service, and it supports locally compiled runtimes.

### States

| State | Meaning | Execution |
| --- | --- | --- |
| `Verified` | A checked signature or attestation met the verified trust policy. | Allowed |
| `LocallyTrusted` | The user explicitly authorised this exact closure identity. | Allowed |
| `Unverified` | The default, and the meaning of a missing record. | Refused |
| `Revoked` | Terminal. | Refused |

`Verified` is reserved until a checked signature path exists. Nothing grants it, the store cannot represent it, and a hash never establishes it. The release assets of one recent upstream llama.cpp build release that was inspected carry GitHub artifact attestations: Sigstore bundles with SLSA provenance v1 from the upstream release workflow. That release has no detached signature files. The reviewed revision is not a release tag, and no attestation for it was found. A future `Verified` path could check such a bundle offline against a pinned trust root, with the bundle supplied by the user.

### Closure

A real shared build is a small executable stub plus the actual code in shared libraries in the same directory, with backends loaded at run time. Hashing only the executable therefore identifies almost nothing.

- `RuntimeClosure::inspect` (`native/core/src/runtime/trust.rs`) takes the open executable and its open directory. It lists the directory and refuses any symbolic link. Its members are every regular file named `*.so` or `*.so.*`, plus the executable's own entry, matched by (device, inode). Other entries are ignored.
- The directory and every member must be owned by the effective user, who must not be root, with no group or world write. This is the `check_owner` rule of scope preparation. The owner's policy is strict: there is no exception for a private single-user group, and Autoference never changes the mode of user-managed files.
- An access ACL (`system.posix_acl_access`, read through the held descriptor) on the directory or a member must not grant write to anyone other than the owner: a named user or group, the owning group or others, unless the mask removes it. This is checked before the mode, so it is its own reason.
- Every ancestor directory, walked through `..` from the held directory to `/`, must be owned by the effective user or root and must not be group- or world-writable. The sticky bit is no exception, so a closure under `/tmp` is refused. This is defense in depth: the identity is bound to content, not location.
- The identity is the SHA-256 of the canonical JSON of the sorted (name, executable flag, size, SHA-256) list, with a domain-separation prefix.
- Every member stays open with its stamp. `recheck` lists the directory again: the same names must still name the held inodes, with no new library, no link and unchanged ownership. It then re-verifies every stamp and digest.
- `ObservedRuntime` accepts only a `TrustedRuntime`. That value exists only after `RuntimeClosure::trust` has looked up the closure's own identity and found `LocallyTrusted` or `Verified`, with a claimed revision equal to `REVIEWED_REVISION`. The launcher executes a duplicate of the held executable handle.
- `run_linux_cpu_reference` rechecks the closure again after keyed admission, by which point the runtime has loaded its libraries. It then reads `/proc/<pid>/maps` of the runtime: every file-backed mapping must be a closure member, a held model file (the runtime maps the model), or a root-owned file without group or world write (system libraries). The mapping check runs again after the measurement, to cover a late `dlopen`. Any refusal ends the run through the existing teardown. The mapping check detects; it does not prevent. A foreign library's initialisers have already run, with the key in the environment, before the refusal.
- The runtime starts with `/` as its working directory, so an empty RUNPATH element does not resolve against the application's directory.
- Each refusal has a stable, path-free reason code (`ClosureError::code`) for a later explanation in the user interface: symlink, ownership, ACL, ancestor, unmapped library, and the rest.
- `RuntimeObservation` carries both `runtime_identity` (the closure) and `binary_sha256` (the executable alone). `binary_sha256` keeps the historical `server_sha256` contract unchanged. Allocation estimates bind to `runtime_identity`.

### Secure import

A legitimate runtime that fails the rules in place, such as an upstream shared build with soname links and 0775 files, is imported instead. `runtime::import::import_runtime` (`native/core/src/runtime/import.rs`, Linux) takes the held source directory, the executable's name and a held destination directory (`runtimes` in Autoference's runtime folder, below).

- It creates a fresh 0700 directory and copies the executable and, transitively, every `DT_NEEDED` library found in the source directory. A needed name absent from the source is left to the system search path, where the mapping check requires a root-owned file.
- A soname link is followed only to a regular file in the same directory: at most 8 links, and no `/` in any target. It is copied as a plain file under the name the loader asks for. A link that leaves the directory refuses the import.
- Each file is created with `O_EXCL` (executable 0500, libraries 0400), written, synced and re-read through the held descriptor; the copy must equal the bytes read from the source. On refusal the partial directory is removed. The source is only read: never changed, never chmodded.
- The imported closure has its own identity and no decision, so it is `Unverified`. Only the explicit `record_local_trust` call trusts it; import never does.
- Every launch sets the runtime's `LD_LIBRARY_PATH` to exactly the held closure directory as `/proc/<supervisor>/fd/N`. It is the only `LD_*` variable in the closed environment, and it ranks above the RUNPATH that still names the source directory. The supervisor hands the value to the launcher under `AUTOFERENCE_RUNTIME_LIBRARY_PATH`, so the launcher (the application itself) never searches the runtime directory; the launcher accepts only `/proc/<parent>/fd/N`. A legacy `DT_RPATH` ranks above `LD_LIBRARY_PATH`; what it loads from elsewhere is refused by the mapping check.
- `DT_NEEDED` libraries are imported. The official llama.cpp downloads (`GGML_BACKEND_DL` builds) link no processor backend and load one beside the program with `dlopen`; for a program that links `libggml.so` and no processor backend, the files `libggml-cpu*.so` and `libggml-vulkan*.so` beside it are imported too, become members of the closure, and are part of what the person trusts. No other backend is imported, `rpc` included.
- A 64-bit little-endian ELF reader with bounds-checked offsets reads `DT_NEEDED`; anything malformed refuses the import.

### Explicit local trust in the application

`LocallyTrusted` has one entry point: `RuntimeTrustStore::grant` (`native/storage/src/runtime_trust.rs`), reached only from the Tauri command `confirm_runtime_trust`. A source test pins that the application calls `.grant(` once.

1. `prepare_runtime_trust` opens the native path dialog (the WebView never supplies or receives a path), imports the runtime into the private `runtimes` folder under the application data directory (`offer_import`), inspects the copy and keeps one pending `TrustOffer`. The WebView receives only the closure digest, the backend (`llama.cpp`), the declared revision and `signature_verified: false`.
2. The WebView shows a modal dialog with the digest, backend and revision and the statement that this is the user's own decision, not a signature. Focus starts on Cancel. Cancel, Escape and closing answer no.
3. `confirm_runtime_trust(identity, confirmed)` takes the pending offer whatever the answer. `grant` refuses with no offer or a different digest (`trust_unknown`) and without confirmation, and stores nothing then. The declared revision is the reviewed revision shown in the dialog.
4. `revoke_runtime_trust(identity)` records a terminal revocation; `RuntimeClosure::trust` then refuses the closure with `Untrusted(Revoked)`. `trusted_runtimes()` lists every copy that is still trusted, also after its choice was forgotten or replaced, so that each can be revoked. It returns no path.

Limits: a compromised WebView could send a confirmation without the user; a native confirmation dialog would close that gap. On a host whose home directory is group-writable, `offer_import` refuses with `runtime-ancestor-group-writable` below the application data directory; Autoference does not change that directory. The pending offer lives in memory and is lost on restart.

### Reference measurement from the application

`offer_import` also returns the held copy (`ImportedRuntime`: open folder and executable). `confirm_runtime_trust` keeps that copy for runs only when the grant succeeds. `run_reference_measurement` takes only the user's time limit from the WebView: a preset name, plus whole minutes when the preset is manual. `TimeLimit::parse` bounds them natively. The command hands the held model file, the held copy and the runtime folder to `native/storage/src/reference_run.rs`.

1. The application starts its own executable through `/usr/bin/systemd-run --user --scope -p Delegate=yes --collect` in the role `--autoference-reference-supervisor`. argv carries only the parent pid and four descriptor numbers. The supervisor checks that the pid is its parent and opens each descriptor once as `/proc/<parent>/fd/N`.
2. `user_scope::acquire` (`native/core/src/supervision/user_scope.rs`) proves the scope before anything else. It requires one cgroup v2 line ending in `.scope`, one cgroup2 mount, ownership by the caller, sole membership and delegated `cpu memory pids`. It then moves itself into `sup`, enables the controllers and hands `work` to `prepare_linux_scope`. Each failure is a stable, path-free refusal. Nothing runs unbounded.
3. The supervisor re-inspects the closure and asks the trust store itself, so a revoked or never-granted copy is refused there (`reference_runtime_untrusted`, `reference_runtime_revoked`). It then runs one `run_linux_cpu_reference` and prints one JSON line. The parent passes on only fixed fields: the placement, whether isolation was weaker, the digests and the v6 record.
4. Cancellation closes the supervisor's stdin. The supervisor is never signalled, so its teardown always runs. The same happens when the application exits.

Limits: the time limit is the owner's choice of 2026-12-17: Quick 5, Standard 10 (recommended) and Extended 30 minutes, or Advanced with 1–1440 minutes. The owner chose the presets and confirmed the 1440 bound, which equals Python's longest session budget. It is a maximum: the run ends when its two repetitions are done. The recommendation is not calibrated yet, because no speed model exists. Adaptive repetition (stopping once the evidence is reproducible), reuse of a comparable profile and a remaining-time estimate are not built. `ReferenceInputs::for_limit` refuses with `reference_inference_disabled` while `autoference_core::INFERENCE_ENABLED` is false. The supervisor role refuses the same way before it acquires a scope, because anyone can start it from argv without the application; only the test fixture binary passes `true`. The status reports the same constant, and it changes only in its own reviewed pull request. It is true since the owner's authorization of 2026-12-23, for measurements the person starts. The supervisor derives the prompt tokens (the runtime's `/tokenize`), the allocation estimate (H03.2 groundwork, not acceptance) and the CPU set and reserve (`hardware.topology` port) itself; no CPU ID leaves it. The fixture test (`native/storage/tests/reference_supervisor.rs`) runs the chain in CI; the same file holds a trial with a real `llama-server` that is run by hand. The held model and copy live in memory and are lost on restart.

### Runtime folder

Imported runtimes, the trust store and the run journal live in one folder: `autoference` below `$XDG_DATA_HOME` (else `~/.local/share`) on Linux, `Autoference` below `%LOCALAPPDATA%` on Windows and below `~/Library/Application Support` on macOS (`runtime_trust::runtime_root`, owner decision of 2026-12-17). `trust::private_folder` opens it only after the deepest existing ancestor and every ancestor above it pass the walk. Missing parts are created through held descriptors and set to 0700 whatever the umask, so a refused chain gets nothing created or copied in it. The folder itself must not be a symbolic link, must belong to the effective user, must be exactly mode 0700 and must carry no write ACL. Otherwise it is refused (`runtime-not-private` and the existing codes) and never changed. The application validates the folder before an import, a trust decision or a run, and opens the trust store through the validated folder's held descriptor, so a link retargeted after the check cannot redirect a confirmation or revocation. An import goes through the same held descriptor, and its pending offer is bound to that folder's identity (st_dev, st_ino), not its path, and that folder stays open until the answer so its inode number cannot be reused: a confirmation is granted only when the folder it walks again is the same folder, so a retargeted intermediate link or a recreated folder at the same path gets `trust_unknown` and the copy is released. The held copy is promoted under the pending-copy lock, so a folder switch cannot leave the previous folder's copy held. The status probe (`trust::probe_private_folder`) creates nothing and agrees with `private_folder`: it refuses as root (`runtime-root`), where the first missing part is a dangling link (`runtime-symlink`) and when the deepest existing part is not writable and searchable for the user (`runtime-io`); `private_folder` now refuses the first two before it creates anything. The supervisor runs `check_private_folder` again on the folder it is handed, before it opens the store or the journal. On Windows and macOS the folder resolves but is refused (`runtime-unsupported`) until their adapters exist.

### Store

`native/storage/src/runtime_trust.rs` keeps one SQLite row per identity: state, backend, claimed revision and the decision date per calendar day. It stores no paths.

- `record_local_trust` refuses a revoked identity.
- `revoke` is terminal and also applies to identities that were never trusted.

### Reviewed manifest

`RuntimePin::reviewed_reference()` is the single production pin. It is a const manifest reviewed in upstream source at `REVIEWED_REVISION`, with citations in `native/core/src/runtime.rs`. The pin no longer carries a digest.

## Threat model limits

- **Same-user attacker:** out of scope. Such an attacker owns the files, the trust store and the process.
- **Load-time window:** the post-admission recheck covers it. If a swap is reverted before the recheck, detecting it depends on inode change times.
- **Libraries outside the directory:** system libraries such as libc and libstdc++ are trusted as root-owned operating-system components. Their ancestors and ACLs are not checked. RUNPATH is not parsed; a library the loader takes from elsewhere is caught by the mapping check after admission, not before. User-owned library locations such as conda or linuxbrew prefixes are refused.
- **Graphics card:** a run on a card (ADR-008, amendment) also maps the card's node, `/dev/dri/renderD<N>`. The mapping check accepts exactly that device: a character device with the number of the chosen card, owned by root, not writable for everyone, and never mapped as executable. The node is open to its group or to the user of the session by design, so the rule for system libraries does not fit it. The driver is a system library and is trusted as such. The runtime can then give work to the card's kernel driver; a fault there can disturb the screen or stop the computer. The closed environment and these checks do not limit that.
- **Mapping identity:** `/proc/<pid>/maps` prints the superblock device, which differs from `st_dev` on btrfs subvolumes. The check therefore stats the mapped path, requires the maps inode number, and compares the path's (device, inode). A same-user swap of that path between mapping and check is out of scope (same-user attacker). Deleted, `memfd` and anonymous-inode mappings refuse.
- **Stock shared builds:** the upstream shared build creates soname symbolic links, and under the common user-private-group umask its files, its directory and its ancestors (often the home directory) are group-writable. Such a build is refused in place. The remediation is the secure import above.
- **Forgeable lookup:** `TrustLookup` cannot be restricted to the store by visibility, because storage depends on core.

## Not done

- No `Verified` granting path.
- No macOS closure inspection, so no `ObservedRuntime` exists there. On Windows `RuntimeClosure::inspect_copy` accepts only a copy in the private folder; the source folder is only read.
- Hosts with a group-writable home directory: the walk refuses the default folder below such a home, and Autoference never changes the home directory's mode. The user can choose another permanent folder in a native dialog (`choose_runtime_folder`). Autoference uses its own `autoference` folder below the chosen one and creates it 0700 (`runtime_trust::own_folder`), so the user does not have to prepare a private folder. A picked folder that already holds the trust store is kept as it is. When a group- or world-writable ancestor refuses the folder, the status names the remedy that applies (`folder_advice`): the home directory itself passes, for example when only `~/.local` was created under umask 002, or the home directory is the cause and only the user can close it. A group with one member is not accepted instead: group membership can come from directory services that cannot be listed, so sole membership cannot be proven. The choice is stored as `runtime-folder-v1` in the configuration folder, as a hint only: the walk runs again before every use, and an unreadable hint refuses instead of falling back to the default. The user can also pick temporary storage, `autoference` below `$XDG_RUNTIME_DIR`, explicitly and for this session only (`use_temporary_runtime_folder`). Switching folders drops the pending offer, the pending copy and the copy held for measurements. A pending offer is bound to the folder that produced it, and a confirmation grants it only when the folder it opens is that folder; otherwise it answers `trust_unknown`. Temporary storage is checked before it is switched on, under one lock shared with the permanent choice. The WebView learns only which choice applies and whether it passes (`runtime_folder_status`), never a path. The status only reads: `trust::probe_private_folder` runs the same walk without creating anything and reports a missing folder as ready when it would be created at first use. A choice whose folder cannot be determined is reported under that choice, not as a chosen folder. Not done: returning to the default folder after choosing another.
- Restart: imports are not reopened after a restart, so the user imports again. The trust decision persists and is found again by the same identity.
- No user interface for import; it is a core function with tests only.
- No ACL check on ancestor directories.
- Another drive at the same place: a picked folder must be on a known local file system (ext, XFS, Btrfs, tmpfs), so network drives are refused. The stored choice is only a path, though. A prepared drive mounted at that path later, with the same owner number and a 0700 `autoference` folder, would bring its own trust decisions. Tying the choice to the folder itself, for example with a random value kept on both sides, is open.
- No user interface for recording or revoking trust.
- No physical run of a real runtime through this gate.
