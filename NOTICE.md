# Licensing and attribution

The source imported from InferenceAutotuner v0.1.1, its tests, parameter catalog, original test transcript and original license retain the MIT terms in [LICENSE](LICENSE). The original copyright notice is preserved. No rights determination sufficient to relicense the imported implementation exclusively under Apache-2.0 has been established; the proposed migration is deferred. New code, tooling and configuration in this repository follow MIT unless explicitly documented otherwise by an operative, rights-cleared licence.

## Prospective official-app licence boundary

[ADR-011](docs/architecture/adr-011-reciprocal-research-programme.md) sets a free official application for participants in the research programme. The source-available intention of the superseded [ADR-004](docs/architecture/adr-004-mandatory-reciprocal-participation.md) is neither adopted nor withdrawn. Neither decision amends a licence. No restrictive licence text has been adopted, no existing MIT permission is revoked, and current MIT software, prior recipients and independently distributed forks retain their applicable rights. Before a new official distribution imposes conditions, inventory copyright/contributor and dependency rights, define file/artifact-level licence scope, obtain reviewed licence and research terms and explicit approval, and update operative metadata and notices without restricting inherited rights. Public source visibility is not itself a licence. Scientific documentation and released dataset rights remain separate.

New, original scientific documentation (README, Markdown research and technical documents, roadmap, contribution and governance documents) is licensed under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/), to the extent that the project holds the relevant rights. This scope does not relicense third-party quotations, cited material, original imported software artifacts or material governed by another license. No third-party model weights, source trees or data have been imported. The schema and synthetic fixture are project-created tooling/examples under MIT; no empirical dataset has been released. CC0 1.0 is a preferred future license for original datasets only following rights, consent and privacy review.

## Colours and symbols of the application design

The owner decided on 22 December 2026 that the colours and symbols of the approved Autoference design are available under MIT. In this repository that covers exactly:

- the symbols in `essential/frontend/assets/signs/`, unchanged copies of the design files. The files beginning with `i-` come from the interface of Baryon OS and those with `af-` were drawn for Autoference with AI. The others were drawn for this project with AI on 23 December 2026, without opening or using a file of another set;
- the colour values in the `:root` blocks of `essential/frontend/style.css`;
- the two installer pictures in `essential/src-tauri/installer/`, drawn only from the symbol `i-device.svg` and these colours.

The marks, logos and names of Baryon OS and Autoference, and everything else of Baryon OS, are not covered and stay reserved. The drawing data of the symbols was compared with Lucide 1.8.0 and Phosphor; only plain straight lines were the same. Their drawn shapes were compared with Adwaita, Yaru and Codicons; some show the same common sign, such as a check mark, a lock or a window, each with its own line. The twelve files drawn on 23 December 2026 came after that comparison and show common signs too. Other sets were not compared, and this is no statement about the rights of others.

## Pictures of the design on the website

The 16 pictures `website/public/assets/*-390-*.png` and `website/public/assets/*-1366-*.png` show designs of Autoference with made-up data. They are not available under MIT. The owner decided on 1 January 2027 that they may stand in this public repository: anyone can see and download them here, all other rights stay reserved.

## Other components

Every package of Autoference Essential contains `THIRD-PARTY-LICENCES.txt` with the licence texts of the Rust packages in the app and of the Rust standard library, and `LICENCE.txt` with our own licence. `tools/essential_package_licences.py` writes the first one before each build. It refuses when a text is missing, also for a new version, a licence is not on its list, or a package brings compiled files that nobody looked at, and without the file no package can be built. The [texts that some packages leave out](essential/licences) come from the same projects or are the standard texts; `dlopen2.txt` leaves out two e-mail addresses. Not covered: Microsoft's Visual C++ runtime (see below), parts that the Windows installer tool itself puts into the MSI, and files that belong to the operating system.

**Visual C++ runtime.** The Windows package contains two files of Microsoft's C++ runtime, unchanged: `vcruntime140.dll` and `vcruntime140_1.dll`. They stand beside the program, so that the app also starts where that runtime is not installed. They come from the Visual Studio of the computer that builds the package and are not under an open-source licence. Copyright Microsoft Corporation. Microsoft's [list](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution) names the folder they come from; the [conditions](docs/development/first-public-release.md#visual-c-runtime) have to be settled before the first public release.

The Python standard library is supplied under its own license. Optional Optuna is a separately installed MIT-licensed dependency (version 4.8.0 tested); llama.cpp is a separately supplied engine under its own MIT terms. Transitive optional dependencies retain their respective licenses. The software neither vendors those projects nor bundles their model files. See [references](research/literature/references.md).

`native/release-trust` uses these packages from crates.io, unchanged and not copied into this repository: `aws-lc-rs` 1.20.0 (ISC, and Apache-2.0 or ISC) and `aws-lc-sys` 0.48.0 (ISC, Apache-2.0, MIT, BSD-3-Clause and choices between them; its `LICENSE` lists each part), with `zeroize` 1.9.2 (Apache-2.0 or MIT). Only the build uses `cmake`, `jobserver` (both MIT or Apache-2.0) and `dunce` (CC0-1.0, MIT-0 or Apache-2.0). The app does not contain them yet. The licence tool will refuse the library until somebody has looked at its assembled Windows objects and put it on the list.

The signature test cases in `native/release-trust/vectors/ml-dsa-65.json` are a selection from [Wycheproof](https://github.com/C2SP/wycheproof) ([Apache-2.0](native/release-trust/vectors/LICENSE-wycheproof.txt)) and from the [NIST ACVP server](https://github.com/usnistgov/ACVP-Server) ([notice](native/release-trust/vectors/NOTICE-nist.txt)). The file names the exact sources.

BaryonOS is the verified repository organization and project attribution entity. Individual authorship, affiliations and ORCID identifiers have not been independently established for publication and are not inferred. Development and initial documentation involved AI-assisted implementation and research support under maintainer direction. AI assistance is not an independent scientific validator or a human author. No peer review, institutional endorsement or archival DOI is claimed.
