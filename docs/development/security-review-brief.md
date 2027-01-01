# A small independent security review: files and questions

For a qualified person outside the project, paid or volunteer (roadmap S02.2).
Nobody has been asked yet. This page fixes the size of the work, so that a
quotation or an offer needs little time. Our own checks and automated tools do
not replace it.

## The program in five lines

Autoference is a desktop app in Rust with a small page in a system web view. A
person picks an AI program (`llama-server`) and a model file (GGUF) on their own
computer. The app copies the program, shows its fingerprint and asks whether to
trust it. Then it starts that copy with limits, measures its speed over a
connection on the same computer and stops it. On request it also asks local AI
programs on this computer which models they have. The app's own code contacts no
other computer. The listed files are about 13,900 lines, tests included.

## What an attacker may control

- The model file: every byte of it.
- The folder that the program is picked from, also while the app reads it.
- Another program of the same person on the same computer, as far as Windows
  lets it reach our files, processes and local connections.
- Later: a downloaded release and the file with its signature.

Out of scope: a person or program that is already administrator, a fault inside
the trusted `llama-server` itself, the website, the research software in Python,
Linux and macOS, and collecting data from participants (that is off).

## Part 1: reading a file that was picked

| File | Role |
|---|---|
| `native/core/src/gguf.rs` | Reads the header of a model file, with limits on size, count and time |
| `native/windows-fs/src/native.rs` | Opens and checks files and folders on Windows |
| `native/windows-fs/src/dialog.rs` | The Windows file window and the questions after it |
| `native/core/src/local_model.rs` | Holds the file in place while it is checked and used |
| `essential/src-tauri/src/selected_windows.rs`, `saved_models.rs` | From the picked file to a result or a saved copy |
| `native/models/src/model_staging/owned/windows.rs`, `native/models/src/model_staging/owned/journaled/local_copy.rs` | Writes the saved copy and repairs an interrupted one |

1. Can a model file crash or hang the app, or make it use unbounded memory?
2. Can a link, a junction or a swap during reading make the app read, overwrite
   or delete a file outside the folder it should use?
3. Is the file that is measured always the file that was checked?

## Part 2: starting another program

| File | Role |
|---|---|
| `native/core/src/runtime/trust.rs`, `native/storage/src/runtime_trust.rs` | What was trusted, and the check before each start |
| `native/core/src/runtime/import_windows.rs`, `pe.rs` | Makes the copy and chooses the libraries that belong to it |
| `native/windows-fs/src/native/provision.rs`, `native/windows-fs/src/policy.rs` | The private folder and who may write to it |
| `native/windows-fs/src/program.rs`, `job.rs` | The started process and its limits on memory and number of processes |
| `native/core/src/runtime.rs`, `native/core/src/supervision/launch_windows.rs` | Arguments and environment of the start |
| `native/storage/src/reference_run/windows.rs`, `essential/src-tauri/src/reference_measurement.rs` | The whole measurement, from start to stop |
| `essential/src-tauri/src/main.rs` | The same program in its second role, as the one that guards the measurement |
| `native/core/src/runtime/loopback.rs`, `native/windows-fs/src/listener.rs` | The local connection, and whether our own process answers on it |
| `native/models/src/lib.rs` | The question to local AI programs, at fixed addresses on this computer |

4. Can anything other than the trusted copy be started, including a library that
   Windows loads from another place?
5. Does the program always stop: after an error, after Cancel, and when the app
   itself is killed?
6. Can another program answer in place of ours, or read the local connection?
7. Every `unsafe` block in `native/windows-fs/src`: are sizes, lifetimes and
   handles right?

Known and accepted, please do judge the wording for users: the started program
runs with the rights of the person. It has limits, but it is not in a sandbox.

## Part 3: the page and the commands behind it

| File | Role |
|---|---|
| `essential/frontend-src/app.ts` | The page |
| `essential/src-tauri/src/lib.rs` | The commands that the page can call |
| `essential/src-tauri/capabilities/essential-status.json`, `essential/src-tauri/tauri.conf.json` | What the page is allowed to do |

8. If the page were taken over, what is the worst it could make the app do
   without a system window in which the person agrees? The question whether to
   trust a program is in the page itself, not in a system window.

## Part 4: the Windows package

| File | Role |
|---|---|
| `essential/src-tauri/tauri.package-dev.conf.json`, `tauri.package-windows.conf.json` | What goes into the package (MSI, not signed by a certificate) |
| `essential/windows-runtime.ps1` | Takes the two Microsoft runtime files that stand beside the program |

9. Can the package, its folder or the libraries beside the app let another
   program replace or load code? Does installing fetch anything from elsewhere?

## Part 5: the signature of a release

| File | Role |
|---|---|
| `native/release-trust/src/lib.rs` | Checks an ML-DSA-65 signature |
| [Proposed rules](../architecture/essential-release-contract.md) | What the app will check, which keys it knows, older versions |

10. Do the rules stop a wrong, older or mixed release? The app does not use this
   code yet, so an answer on paper is enough.

## Practical

- Fix the commit first and name it in the report. The listed files change.
- Build and test on 64-bit Windows: `cargo test --manifest-path native/Cargo.toml`
  and `cargo test --manifest-path essential/src-tauri/Cargo.toml --lib`. The [first public release](first-public-release.md) page says how a
  trial in the app goes. Use made-up files and a computer without personal data.
- Report a fault privately, as [SECURITY.md](../../SECURITY.md) says. No public
  issue before it is repaired.
- Asked for: each fault with the file, how to reach it, how serious it is and a
  proposed repair; per question what was checked and what was not.
- Ready when every critical or high fault is repaired and looked at again, or the
  owner has accepted the remaining risk in writing.
