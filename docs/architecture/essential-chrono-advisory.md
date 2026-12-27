# Essential target dependency evidence and chrono maintenance advisory

## Follow-up on 2026-12-27

The [Tauri update in #333](https://github.com/BaryonOS/Autoference/commit/64f019d4a614be557563463096440ffeaf57290d)
removed both the `chrono` package and its dependency edge from the Essential
lockfile. The [lock on main](https://github.com/BaryonOS/Autoference/blob/1c7a8e464f538d69db50267549e973d8f8059b98/essential/src-tauri/Cargo.lock)
still omits it. The target dependency and feature step in the protected
[Linux](https://github.com/BaryonOS/Autoference/actions/runs/52093768378/job/161078442985),
[Windows](https://github.com/BaryonOS/Autoference/actions/runs/52093768378/job/161078442852)
and [macOS](https://github.com/BaryonOS/Autoference/actions/runs/52093768378/job/161078442750)
builds shows `serde_with 3.25.0` with only `macros` and no `chrono` entry.
The following command reproduced each normal and build graph locally.

```sh
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin
do
  cargo tree --locked --offline --manifest-path essential/src-tauri/Cargo.toml \
    --target "$target" --edges normal,build --format '{p} features={f}'
done
```

The audit now blocks any recurrence of the former exception, including the
original informational record. The observations below describe the earlier
revision. Release packages still require their own inventory and independent
supply-chain review.

## Original assessment of 2026-12-08

Status: source and build-log assessment of [issue #73](https://github.com/BaryonOS/Autoference/issues/73), 2026-12-08. Reconciled source [`3c51eefd75ae6f02919b6d9c256cf3410f7eb0d4`](https://github.com/BaryonOS/Autoference/commit/3c51eefd75ae6f02919b6d9c256cf3410f7eb0d4). This is not an independent security audit or release-risk acceptance.

## Observed dependency path

The locked Essential graph contains `tauri 2.13.0`, `tauri-utils 2.11.0`, `serde_with 3.25.0` and `chrono 0.4.45`. The latter appears only as a dependency of serde_with in the lockfile. The [exact tauri-utils manifest](https://github.com/tauri-apps/tauri/blob/tauri-utils-v2.11.0/crates/tauri-utils/Cargo.toml) declares serde_with without enabling additional features. The [exact serde_with manifest](https://github.com/jonasbb/serde_with/blob/v3.25.0/serde_with/Cargo.toml) declares chrono as optional, activated by chrono_0_4 (or its legacy alias); default features are std and macros. The weak chrono feature references do not activate that dependency by themselves. A Cargo.lock can retain optional dependencies even when they are not active in a particular build.

[RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) classifies chrono as INFO/Unmaintained with all versions affected and no patched version. An arbitrary pin or downgrade cannot resolve that maintenance status. No actual vulnerability is waived here; do not broaden the security track's narrow development advisory policy.

## Actual pre-change verification evidence

Native merge-group [run 48169990675](https://github.com/BaryonOS/Autoference/actions/runs/48169990675) completed successfully on the following hosts. Full job logs were inspected for chrono and the related crates:

| Host | Job | Observed |
|---|---|---|
| x86_64-unknown-linux-gnu | [147845058013](https://github.com/BaryonOS/Autoference/actions/runs/48169990675/job/147845058013) | chrono 0.4.45 downloaded; no chrono Compiling/Checking line found; serde_with, tauri-utils and tauri compiled; actual Linux debug startup/IPC passed |
| x86_64-pc-windows-msvc | [147845058455](https://github.com/BaryonOS/Autoference/actions/runs/48169990675/job/147845058455) | chrono downloaded; no chrono Compiling/Checking line found; Tauri compile check passed |
| aarch64-apple-darwin | [147845058392](https://github.com/BaryonOS/Autoference/actions/runs/48169990675/job/147845058392) | chrono downloaded; no chrono Compiling/Checking line found; Tauri compile check passed |

These observations support the optional-dependency explanation but do not by themselves prove absence from all compilation units or shipped packages. The native workflow now records the locked normal/build dependency tree and enabled features on each actual runner host using [cargo tree](https://doc.rust-lang.org/cargo/commands/cargo-tree.html), after the existing successful Tauri compile check. No dev edges, model downloads, extra build, dependency changes or advisory suppression are introduced. A resolved tree is additional build-input evidence, not proof of actual binary linkage. Future native target/release feature changes require fresh evidence, and release SBOM review must separately cover actual shipped contents, system libraries and build tools.

## Remaining disposition

- Verify the new step on the exact PR head and protected merge group. Inspect the active serde_with features and whether chrono appears in the normal/build graph on each observed host. Do not equate lockfile presence or download with compilation; if a target activates chrono, trace its active feature path and coordinate a supported upstream feature/dependency change.
- Preserve the existing lockfile and visible advisory unless a supported upstream change genuinely removes the affected dependency. Avoid a dependency fork solely to erase an informational warning. Reassess upon advisory, version, target or feature changes.
- Keep issue #73 open until the target-specific evidence and independent release supply-chain review support a documented disposition, or a supported upstream remediation removes the dependency. If the advisory remains in build inputs, retain its visibility and require explicit reviewed release-risk disposition; no release approval or independent review is claimed here.
