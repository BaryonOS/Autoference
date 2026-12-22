# ADR-010 — Rust-native product runtime

- **Date:** 2026-12-22.
- **Status:** Implements the project owner's decision of 2026-12-22. It replaces the sentence in AGENTS rule 11 that preserved the Python research engine without a condition.
- **Scope:** every part of Autoference that a user runs, on every supported platform, and every release package.
- **Relationship:** supplements [ADR-005](adr-005-general-adaptive-optimization.md) and [ADR-006](adr-006-baryonos-exclusive-adaptive-engine.md). The product boundary of ADR-006 is unchanged: the permanently adaptive system-wide engine stays exclusive to BaryonOS.

## Decision

The Autoference product runtime is Rust-native. A user of the final product does not install Python, pip or a virtual environment.

1. Existing Rust implementations are reused before anything new is written.
2. An obsolete or duplicate implementation is removed once functional equivalence of its replacement is shown, and not before.
3. Python stays only where it has demonstrable value: research, independent verification of the Rust contracts, development tooling, or an external backend that itself requires it.
4. A Rust replacement of the Optuna search is compared with it on identical workloads, search spaces, evaluation budgets and quality criteria, over several seeds, before the Python search is retired. A proven algorithm is not replaced by a weaker one.
5. Shared Rust components are built so that BaryonOS can use them directly, without a Python interpreter, through explicit versioned contracts.
6. Full functionality, platform compatibility, security and user experience are preserved through every migration step.
7. An automated check in CI refuses new Python in the product runtime, including transitive runtime dependencies and the contents of release packages actually built.
8. These conditions are part of [AGENTS.md](../../AGENTS.md) rule 20.

## Migration per component

Each component moves in this order, one component per change where possible:

1. Establish what the existing implementation does.
2. Pin that behavior with regression tests or cross-language fixtures.
3. Implement or reuse the Rust equivalent.
4. Compare functionality, performance and reliability on the same inputs.
5. Validate the supported platforms. Compilation alone is not support.
6. Remove the Python implementation and its dependencies, and shrink the record below.
7. Update the architecture documentation and CI.

Components that force a user to install Python go first.

## Inventory at the time of the decision

Taken from the tracked files, not from documentation. The last column states whether Rust code for the same purpose exists; equivalence has not been established for any row and is the subject of step 4 above.

| Part | Kind | Forces Python on a user | Rust code for the same purpose |
|---|---|---|---|
| Research engine: `autotune.py` and 15 further root modules (about 6,000 lines together with the three modules listed separately below; standard library only) | Product, and reference implementation for cross-language contract fixtures | Yes: the documented installation runs `python3 autotune.py` | Partly: hardware, GGUF, runtime launch, supervision, measurement, qualification contracts and storage exist in `native/`; the search loop, guided setup and command line do not |
| Search in `optimizer.py`: built-in model-based search, optional Optuna | Product | No: Optuna is an optional extra | No; `native/core` has selection by Pareto dominance, not a search |
| Live dashboard in `dashboard.py` (optional Rich) | Product | No: optional, with a standard-library fallback | No |
| Terminal interface `orbitaal_tui/` (Textual and Rich) | Product, temporary ([#391](https://github.com/BaryonOS/Autoference/issues/391)) | Yes: needs `pip install` | No |
| `legacy.py` | Read-only import of historical hypotheses | Only as part of the engine | No; candidate for retirement |
| Essential desktop application (`native/`, `essential/src-tauri`, about 61,000 lines) | Product | No | Is Rust |
| `collective/learning/` (6 files) | Research and verification on generated fixtures, run offline in CI | No | Partly, in the contract crates |
| `tools/` (39 files) and `.claude/scripts/` | Development and CI tooling | No | Not applicable |
| `tests/` (74 files) | Verification | No | Not applicable |
| llama.cpp server | External backend | No: it is a native executable | Not applicable |

Declared Python dependencies at the time of the decision: none required; optional `optuna`, `rich`, `jsonschema`, `PyYAML`, and `textual` for the terminal interface.

## Enforcement

[`python-runtime-boundary.json`](python-runtime-boundary.json) records the Python that remains: product files, research files, requirement files, console entry points, declared dependencies and every distribution the CI environments resolve. `tools/python_runtime_boundary.py` checks three things:

- **Source.** A tracked Python file, or a file with a Python shebang, outside `tests/`, `tools/` and `.claude/` must be in the record. The declared dependencies, requirement files and entry points must equal the record. The package may not declare a required dependency, other Python package declarations are refused, and no Rust lock file may contain a crate that embeds Python.
- **Environment.** Every distribution in the resolved CI environments, transitive ones included, must be in the record.
- **Package.** Each built release package or application bundle contains the product executable and no Python source, script, bytecode, interpreter, standard library or installed distribution, and no nested archive that hides its contents. A Debian package does not depend on a Python package.

Against the base commit of a change, every list may only shrink, with one exception: the list of resolved distributions. An upstream release can add a transitive distribution without a change here; the environment check then fails until a reviewed change adds the name. New product Python, a new declared dependency or new research Python outside `tests/` and `tools/` needs a decision that supersedes this one, and a change to the checker.

## Limits

- The record lists what exists; it does not claim that any listed Python is acceptable in the final product.
- The package check reads member names and the first bytes of each file. It does not detect an interpreter that is statically linked into the executable under another name.
- A pull request is checked with its own copy of the checker, and `tests/`, `tools/` and `.claude/` are exempt. A change that weakens the checker or places product code there is visible in review but is not refused automatically.
- The environment check covers the environments CI resolves on Linux. A dependency that resolves only on another platform is not seen.
