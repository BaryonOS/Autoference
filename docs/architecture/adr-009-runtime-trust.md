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
- The directory and every member must be owned by the effective user, who must not be root, with no group or world write. This is the `check_owner` rule of scope preparation.
- The identity is the SHA-256 of the canonical JSON of the sorted (name, executable flag, size, SHA-256) list, with a domain-separation prefix.
- Every member stays open with its stamp. `recheck` lists the directory again: the same names must still name the held inodes, with no new library, no link and unchanged ownership. It then re-verifies every stamp and digest.
- `ObservedRuntime` accepts only a `TrustedRuntime`. That value exists only after `RuntimeClosure::trust` has looked up the closure's own identity and found `LocallyTrusted` or `Verified`, with a claimed revision equal to `REVIEWED_REVISION`. The launcher executes a duplicate of the held executable handle.
- `run_linux_cpu_reference` rechecks the closure again after keyed admission, by which point the runtime has loaded its libraries. A mismatch ends the run through the existing teardown.
- `RuntimeObservation` carries both `runtime_identity` (the closure) and `binary_sha256` (the executable alone). `binary_sha256` keeps the historical `server_sha256` contract unchanged. Allocation estimates bind to `runtime_identity`.

### Store

`native/storage/src/runtime_trust.rs` keeps one SQLite row per identity: state, backend, claimed revision and the decision date per calendar day. It stores no paths.

- `record_local_trust` refuses a revoked identity.
- `revoke` is terminal and also applies to identities that were never trusted.

### Reviewed manifest

`RuntimePin::reviewed_reference()` is the single production pin. It is a const manifest reviewed in upstream source at `REVIEWED_REVISION`, with citations in `native/core/src/runtime.rs`. The pin no longer carries a digest.

## Threat model limits

- **Same-user attacker:** out of scope. Such an attacker owns the files, the trust store and the process.
- **Load-time window:** the post-admission recheck covers it. If a swap is reverted before the recheck, detecting it depends on inode change times.
- **Libraries outside the directory:** system libraries such as libc and libstdc++ are trusted as operating-system components. RUNPATH is not parsed, so a runtime that loads libraries from elsewhere is not covered.
- **Stock shared builds:** the upstream shared build creates soname symbolic links, and under the common user-private-group umask its files and directory are group-writable. Such a build is refused in place. It must be trusted as a copy without links and without group write, or the rules need an amendment.
- **Forgeable lookup:** `TrustLookup` cannot be restricted to the store by visibility, because storage depends on core.

## Not done

- No `Verified` granting path.
- No Windows or macOS closure inspection: `RuntimeClosure::inspect` is Linux-only, so no `ObservedRuntime` exists on those platforms.
- No user interface for recording or revoking trust.
- No physical run of a real runtime through this gate.
