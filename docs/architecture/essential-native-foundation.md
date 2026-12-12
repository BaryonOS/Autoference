# Autoference Essential: native foundation (Stage A, first slice)

Status: historical foundation and incremental implementation ledger; not a functional AI consumer application or a production release. The [persistent Essential handover](../development/essential-handover.md) supersedes older status and platform-evidence statements with the latest verified checkpoint. The scientific engine, watchdog, CLI and Orbitaal TUI remain authoritative and unchanged. ADR-002 P0 remains an initial-stage requirement.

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

## Native Rust-first continuation: A2 inventory and first B presentation slice

The [local profile integrity checks](local-qualified-profiles.md#persistence-and-failure-behavior)
apply before the desktop counts stored incumbents. Missing history or
inconsistent source links suppress the whole inventory.

The maintainer's 2026-12-08 clarification binds all new consumer application/backend functionality to Rust; TypeScript, HTML and CSS are presentation only. The independently functioning Python research engine is not rewritten here and must not become a production runtime dependency. Native implementations must share the existing scientific schema, identity, evidence, compatibility and qualification rules, with cross-language contract tests; an unverified native path must abstain.

The portable Rust storage crate reads the existing default engine database. Inventory, latest-session analysis and selected CPU reuse share a read-only, query-only SQLite opener with trusted schema disabled, a short busy timeout and SQLite NOFOLLOW. Each reader retains its own progress and snapshot checks. Inventory checks schema versions and counts structurally consistent incumbent pointers by objective. It does not initialize, migrate, recover, quarantine or change research records. The frontend receives no raw empirical records or SQL. A missing default path says nothing about other stores. The renderer cannot select arbitrary paths, commands or queries.

The opener checks ancestors from the root and refuses symbolic links and Windows reparse points before checking for an absent database. It rejects nonregular database, WAL, shared-memory and rollback journal entries, including multiply linked Unix files. An absent database stays absent. SQLite can create ordinary WAL and shared-memory files during a read. Keeping normal locking allows readers to see committed data from a live writer. These checks assume a trusted parent directory. They do not prove ownership, exclude concurrent directory replacement or verify Windows hard-link counts.

Stored pointers are **unverified**. They are not candidates for activation until native implementations reproduce source-evidence qualification, effective projection, compatibility, current admission and independent safety. No profile configuration is returned or applied; rollback of active runtime settings is not implemented. Existing Python transactional promotion/quarantine semantics remain unchanged. The inventory fixture is produced by the actual Python store in CI and tests the native schema reader after quarantine/fallback; it does not yet test scientific identity or qualification parity. The fixture and Python CI tooling are not shipped or invoked by the application.

The native core also inspects a bounded desktop PATH for explicitly named executables, without executing or contacting them, inspecting models or observing foreground applications. This is a partial hint only; no proof of running, compatible, manageable or optimizable status. Mobile PATH inspection is disabled. A filesystem operation can still wait on the OS; the entry limit is not a hard I/O timeout.

The new responsive TypeScript presentation has overview, knowledge, runtime hints and session settings, English/Dutch text, keyboard navigation, focus and reduced-motion behavior, original reference logo and existing pinned Orbitaal color roles. It is not complete onboarding, icon-system or accessibility acceptance. The TypeScript compiler is a development-only dependency. The future reciprocal policy is displayed but not enforced. No Python runtime, inference library, external connection, model download or research transmission is added.

Build verification must compile the TypeScript source before the Tauri build. The Linux smoke probe uses a disposable home and engine-generated fixture, confirms sequential native IPC from a real webview, and records main-process startup/CPU/RSS and debug executable size. It does not measure WebView child processes, prove visual acceptance or validate installers or physical inference. Windows/macOS compilation is not platform startup support. Dependency locks, actual CI results and measurements must be verified before merge; no such result is claimed by this section.

Dependency review: select rusqlite 0.43.0 with bundled SQLite 3.54.1 rather than the initial draft's 0.32.1, because the upstream SQLite CVE register records security fixes after that older bundled version. See https://docs.rs/crate/rusqlite/0.43.0 and https://www.sqlite.org/cves.html . Test the minimum bundled SQLite version in the Rust storage suite; do not infer a comprehensive security audit from that check. The initial Windows npm prefix failure is addressed by an explicit workflow working directory.

## Native device and onboarding slice (Stage B)

The desktop `hardware_inventory` command now also runs a bounded processor
inspection independently of basic memory and accelerator reporting. Device
shows only detected instructions from the existing x86 or Linux AArch64
checks in the application process. Build flags can affect those checks.
Missing or unsupported reports remain unknown. See the Rust
[AArch64 detection limitations](https://doc.rust-lang.org/std/arch/macro.is_aarch64_feature_detected.html).

On Linux the same read-only probe counts reported online processor packages,
NUMA nodes including CPU-less nodes and unified L3 cache instances. It skips
DIMM inspection. CPU masks, local group IDs and per-node memory values stay
out of IPC. A changed online set discards group counts independently of
process feature checks. Unknown or absent L3 reports give no count. None of
these observations establish physical topology, usable thread budgets,
runtime instruction support or permission to launch. Nothing is stored or
sent to research services by this probe.

Desktop hardware inventory uses sysinfo 0.40.5 with only its system and GPU features enabled. The adapter requests aggregate CPU and RAM details and GPU device information, not processes, network, users or personal behavior. It reports capabilities separately from available RAM and GPU memory-use snapshots; no admission is inferred from them. Dedicated VRAM can be unavailable (including unified memory). No persistent device identifier or PCI address is passed to the renderer. GPU driver/runtime mapping, topology/cgroup limits, temperature and independent safety checks remain outstanding. Mobile adapters abstain. See https://docs.rs/sysinfo/0.40.5/sysinfo/struct.System.html and https://docs.rs/sysinfo/0.40.5/sysinfo/struct.Gpus.html.

The local model-cache adapter enumerates only fixed default desktop model roots, bounded per root to 2048 entries and eight levels. It never follows directory symlinks intentionally, reads file contents, or returns filenames/paths. Filesystem changes and OS-level I/O latency remain limitations; this is not a filesystem sandbox or a verified inventory. The cache paths are hints, not exhaustive installation discovery. Ollama manifest entries, GGUF directory entries and symbolic snapshot entries are not verified weights or unique model counts. See https://lmstudio.ai/docs/app/advanced/import-model and https://docs.jan.ai/desktop/data-folder. Jan thread and conversation directories are outside the inspected scope. Custom paths, running services, model integrity and compatibility are not verified.

The new six-field first-use preferences form is validated by a portable Rust finite-choice contract. A native SQLite app-preferences file in the application configuration directory is created only on explicit save; it contains local user-declared intended task, language, priority, input modality, storage budget and responsiveness preferences, not experiments, research identity or behavior history. Transactional saves and version checks preserve prior settings. The scientific database remains the single authoritative research store. No model selection, download, permission to compute or contribution authorization follows from preference submission. The UI language is still session-scoped. No Python application runtime, inference library or external connection is introduced. Platform builds and actual startup verification are required before merge; no empirical resource or compatibility claim is made here.

Preference reads and saves share the local database path checks above.
An orphaned SQLite helper prevents first use. The first explicit save
creates a new file exclusively and requests owner-only permissions for new
Unix directories and files. Existing permissions are left intact. The v1
reader and writer accept only the original table declaration and no extra
schema objects. An unexpected schema prevents both presentation and update.
The directory must remain under trusted local control throughout the call.

## A2 native scientific identity contract slice

The new dependency-light Rust contracts crate ports the existing `research_campaign.py` v1/v2 measurement identity, stored-identity verification, GPU mapping and link identity, `catalog.py` inactive GPU configuration projection and `knowledge_contract.py` local exploration key for the existing v6 cold-screen protocol. It is not a second schema or a collective key. Python remains the reference for cross-language tests. Test vectors are generated in disposable CI storage from the original Python functions (not from manually invented expected hashes). Canonical JSON reproduces Python's sorted ASCII escaping for integer-only JSON values; unsupported float spellings, nonstandard CPU inventory text, invalid or oversized fields abstain. Full malformed-input parity and future protocols require additional tests. This slice is not connected to activation or native application IPC, does not verify measured source qualification or deduplicate physical experiments, and does not change the existing Python engine or records. No runtime Python dependency is introduced. Native admission, safety, evidence validation and authoritative current domain construction remain required before use.

The native contract crate additionally ports the existing seven named quality checks, guard completion evidence, v6 cold-request token accounting, repeat medians, required 2048/8192-token validation, weighted final metrics and screen spread gate. CI compares accepted and rejected disposable records against the unchanged Python qualification functions. This is the measurement gate, not source-lineage verification, current admission, general quality equivalence or an activation path. Exact evidence digest reproduction and native source/rollback integration remain separate gates.

## Local model metadata adapter (Stage C discovery slice)

Native Rust provider adapters inspect the documented Ollama GET /api/tags and /api/ps, LM Studio GET /api/v1/models and generic OpenAI-compatible GET /v1/models default IPv4 loopback endpoints, only following a user-initiated local inventory action. The generic endpoint is deliberately not labelled as llama.cpp. Fixed endpoints, no proxy, redirects disabled, bounded total request timeout and response size, no credentials or private model data in requests, and one concurrent inspection prevent the renderer from acquiring arbitrary HTTP authority. No process launch, model load, inference, downloads, external public catalogue requests or research transmission is implemented. A response is not proof of server identity or local inference: an independently installed proxy may forward requests. Loaded state is provider-reported and may be unknown. Authentication, custom ports, mobile support, runtime integrity, modality/language suitability and actual resource admission remain unverified. Returned model names are local presentation data, not research payloads. The Hugging Face public metadata adapter parses offline fixtures only; external catalogue transport and downloads require their own authorization boundary. No model is recommended on incomplete evidence; compatibility remains unverified. See https://docs.ollama.com/api/tags, https://docs.ollama.com/api/ps, https://lmstudio.ai/docs/developer/rest/list, and https://huggingface.co/docs/hub/en/api. The client does not own collective infrastructure, training orchestration or the research backend.

## Unsigned development package verification (Stage E)

A separate standard-runner workflow builds development-only Debian, Windows MSI and macOS application bundles using the pinned Tauri 2.13 CLI and existing Rust dependency lock. The package override keeps production distribution disabled in the default configuration; it adds no updater, release publication, signing credentials or hosted infrastructure. Release builds use thin LTO and stripped symbols, not an asserted performance improvement. The Linux probe extracts the package into disposable storage, starts the actual optimized executable under Xvfb with a generated local database, checks a visible application window and measures observed process-tree RSS/PSS, CPU, binary and package sizes. RSS may double-count shared pages; exited/new child processes and physical workloads are not included in the CPU sample. Windows/MSI and macOS bundle checks establish only build and file structure until their installer/startup tests are completed. No artifacts are uploaded or released. Apple/mobile signing, native permission and inference acceptance, and all production/legal distribution gates remain unresolved. See https://v2.tauri.app/distribute/ and https://v2.tauri.app/reference/cli/.
