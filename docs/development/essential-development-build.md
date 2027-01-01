# Downloadable Essential development builds

The existing **Essential unsigned development packages** workflow can provide a
downloadable snapshot of the native Rust/Tauri application. Run it manually on the
desired integrated branch or commit. After each platform's existing checks pass,
the workflow uploads a platform-specific `essential-development-...` artifact,
retained for seven days. Pull-request runs continue to verify packages without
uploading application binaries. This is a development download, not a published
or signed release.

## Contents and platform evidence

| Platform | Download contents | Existing verification |
| --- | --- | --- |
| Linux | Debian package | Ubuntu 24.04 x86-64 build, extracted executable window probe and isolated package removal checks |
| Windows | MSI installer | Native runner build, package file inspection and a start of the unpacked program; installation unverified |
| macOS | Application bundle in `.app.tar.gz`, preserving executable permissions | Native runner build and bundle structure; installation/startup unverified |

Each download contains `SOURCE_COMMIT.txt`, `development-build.json`,
`SHA256SUMS` and a brief `README.txt`. The receipt records artifact names, sizes,
SHA-256 hashes and the clean checkout HEAD supplied by the workflow.
The receipt and README also record the application version from the Tauri
configuration and the exact compiler host target reported by `rustc -vV`.
The macOS architecture is recorded explicitly instead of inferred from the runner
label. Only the existing Linux x86-64, Windows x86-64 MSVC and macOS Intel/Apple
Silicon target triples are accepted. This identifies the build, not platform
qualification.

Before collection and again before writing the receipt, the helper requires
the requested HEAD and a clean Git index and working tree, including absence of
nonignored untracked files. The exact JavaScript files emitted from the current
TypeScript modules are declared build outputs in `essential/.gitignore`, alongside
the existing dependency and target-directory exclusions. New authored source
files are not silently accepted as generated output.

Source cleanliness alone cannot prove that a preexisting binary was built from
that source. The workflow's fresh checkout and preceding build/verification steps
provide that source-to-build context; this local collector does not reconstruct
or independently authenticate it.

Checksums cover all supplied files except the checksum list itself. They detect byte changes
relative to the downloaded list; they do not authenticate a publisher. Existing
Linux manifest, SBOM, signature-fixture and rebuild evidence artifacts remain
separate and unchanged. The Linux-only release-manifest contract is not extended
to other platforms.

The bundle helper selects only the expected package files. It refuses missing,
empty, duplicate, linked or unexpected outputs, a source SHA different from
checkout HEAD, dirty source state and an existing destination directory. It does not collect the
entire Cargo target tree or diagnostic logs. The helper is standard-library
development tooling; Python is not shipped with or required by the application.

## Application scope

The development app exposes local preferences, hardware/runtime and model
metadata inventory, an unverified model shortlist, research inventory and bounded
analysis of existing local research records. Portable native contracts and
software fixtures are included in the repository but do not by themselves enable
application workflows.

On Linux the current app runs a local model only when the person starts a
measurement, with the model and the runtime they chose and trusted. On Windows and
macOS it starts no model. It does not install models, change other programs or
transmit research contributions. The download does not enable these functions,
change participation policy or grant physical-test authorization.
Production signing, authenticated updates, independent release review and physical
platform qualification remain separate work. The native app and independent
Python research engine keep their existing boundaries.

## Rebuild or collect locally

Use the exact toolchains in `.github/workflows/essential-package-verify.yml` and
the platform's Tauri build dependencies. From `essential/`:

```sh
npm ci --ignore-scripts --no-audit --no-fund
python3 ../tools/essential_package_licences.py
npm run tauri -- build --ci --no-sign --config src-tauri/tauri.package-dev.conf.json --bundles deb -- --locked
```

Use `app` on macOS. On Windows, first run `./windows-runtime.ps1` in PowerShell. It needs
Visual Studio 2026 with the exact runtime version that the script names. Then build with a second settings file; without it the package
links the Visual C++ runtime into the program, a form that we do not distribute:

```sh
npm run tauri -- build --ci --no-sign --config src-tauri/tauri.package-dev.conf.json --config src-tauri/tauri.package-windows.conf.json --bundles msi -- --locked
```

Run the existing applicable package
verification before distributing an output. From the repository root, collect a
Linux package into a new directory outside the source checkout:

```sh
python3 tools/essential_package_development_bundle.py \
  --root . --platform Linux --source-commit "$(git rev-parse HEAD)" \
  --target "$(rustc -vV | sed -n 's/^host: //p')" \
  --output /path/to/new-development-download
```

The equivalent platform arguments are `Windows` and `macOS`. The helper does not
build or validate platform startup itself. The workflow runs it only after its
existing platform checks have succeeded.
