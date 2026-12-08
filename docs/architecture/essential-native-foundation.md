# Autoference Essential: native foundation (Stage A, first slice)

Status: implementation in review; not a functional AI consumer application or a release. The scientific engine, watchdog, CLI and Orbitaal TUI remain authoritative and unchanged. ADR-002 P0 remains an initial-stage requirement.

## Boundaries and ownership

- The dependency-free Rust workspace in native/ contains portable status, discovery/admission distinctions and a strict local exploration-key type plus a read-only lookup trait. It has no execution, process-control, storage or network authority.
- essential/src-tauri/ is a separate Tauri 2 adapter consuming that workspace. A single status command is restricted to the main local webview. No shell, filesystem, HTTP, updater or inference plugin is installed.
- The initial static HTML/CSS/JavaScript shell displays actual status or an explicit unavailable state. This is a reversible low-dependency scaffold before the TypeScript consumer interface. No claim of completed design-system or accessibility acceptance.
- knowledge_contract.py extends the existing Python identity and explicit-resume functions. It adds a local-only, versioned exploration key derived from verified measurement identity, projected effective settings and execution/workload/objective. Neutral CPU-only GPU fields are removed only after existing projection validates them. Actual GPU mapping and link evidence are necessary for hybrid keys. The read-only index uses the existing SQLite records and explicit authorized source scope; it does not duplicate or export the research database. No writer, automatic admission, remote API, or empirical import is implemented.
- Existing database.py/research_campaign.py/catalog.py remain the authoritative storage and compatibility owners. The local_knowledge.py module on main extends the same SQLite connection with explicit scoped incumbent and evidence lineage; native IPC, automatic selection and scientific review of the observed-range rule remain outstanding. Do not equate v6 smoke validation with general quality equivalence. Do not treat the local exploration key as a privacy-approved collective key. Native IPC for the knowledge reader, approved collective contracts, and guarded automatic activation remain outstanding.
- This development build has external transmission disabled. The future official product follows ADR-004 and CR-001 revision 2; no participation restriction or transmission is activated here. Existing MIT rights and local research remain unchanged. The native status command is not a guard or authorization mechanism. Linux-specific safety mechanisms must not be assumed equivalent elsewhere.

## Platform evidence matrix

| Target | Architecture target | Compilation | Package/startup | Discovery | Inference/optimization/research | Physical safety |
| --- | --- | --- | --- | --- | --- | --- |
| Linux x86-64/ARM64 | Yes | Not verified | Not verified | Process target only | Not implemented in Essential | Not verified |
| Windows x86-64/ARM64 | Yes | Not verified | Not verified | Process target only | Not implemented in Essential | Not verified |
| macOS Intel/Apple Silicon | Yes | Not verified | Not verified | Process target only | Not implemented in Essential | Not verified |
| Android, iOS, iPadOS | Yes | Native project generation pending | Not verified | Not implemented | Not implemented | Not verified |
| ChromeOS via Android/Linux | Target route | Not verified | Not verified | Not implemented | Not implemented | Not verified |
| BaryonOS | Future portable core consumer | Not verified | Not verified | Not implemented | Not implemented | Not verified |

Available parallelism is a current process estimate, not the physical core count. No absence of local AI can be inferred from this shell.

## Development verification

From a checkout with a stable Rust toolchain: run cargo test --locked --manifest-path native/Cargo.toml, then cargo check --manifest-path essential/src-tauri/Cargo.toml with platform dependencies. Only a real Tauri launch can verify IPC. The first compile matrix is Linux/Windows/macOS runner-native, not all architecture combinations. Tauri dependencies are major-version constrained but not yet locked; establish a resolved lockfile and dependency review before reproducible builds or distribution. Mobile projects, packages, signing and measured overhead remain pending.

The Python regression test is included in the existing unittest harness. The fixture database is in memory only. Routine tests use no model weights, GPU inference or user research data.

## Source and brand provenance

Tauri 2 project layout, command and capability requirements: https://v2.tauri.app/start/project-structure/ ; https://v2.tauri.app/develop/calling-rust/ ; https://v2.tauri.app/security/capabilities/ ; platform prerequisites: https://v2.tauri.app/start/prerequisites/ . No production release or third-party dependency footprint has been measured.

The shell's CSS role subset is derived from the existing Orbitaal TUI token snapshot, upstream ds-1.1 commit 5d2fe7a1577c469cb2ad84aae896985fa43144c2. The exact original reference raster is reused, not relabeled as the original source SVG. The small development icon is a rasterization of the documented upstream reconstruction, not new brand artwork or an approved installer icon. See the [existing brand notice](../../orbitaal_tui/brand/NOTICE.md). The owner's original source SVG was not available. No BaryonOS repository changes are made.

## ADR-003 reconciliation

Main advanced during this slice to include [ADR-003](adr-003-autonomous-workload-research.md) and [AW-P1](../../research/protocols/autonomous-workload-v1.md). Their domain-extensible generated workload requirements are preserved. The local exploration key is explicitly restricted to the existing inference screening workload, not a canonical identity for future OS or mixed-workload research. No actual user activity, application history or content is observed or collected by Essential. Future workload registries must share the P0 ownership boundary, add domain, generator/scenario, phase and objective identities, and retain separate validation and independent physical-test authorization.

## ADR-004 and collective staging reconciliation

The branch now preserves the merged [ADR-004](adr-004-mandatory-reciprocal-participation.md), [local profile store](local-qualified-profiles.md), [Cloudflare staging](cloudflare-staging.md), and [collective learning pipeline](collective-learning-compute.md). The status contract calls the current offline shell a development build, not a future nonparticipating official edition. Neither the new local profile module nor the fixture-only collective pipeline is connected to native IPC yet. No production participant service, upload or training is enabled.
