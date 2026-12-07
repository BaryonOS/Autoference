# Repository initialization verification

**Date:** 2026-12-07. **Evidence class:** direct software-level verification in the development environment; not independent hardware validation.

| Check | Result |
| --- | --- |
| Original archive integrity and SHA-256 inventory | Both ZIP archives passed CRC checks; full member inventory retained |
| v0.1.1 unit and regression suite | 32 passed, Python 3.13.5 / Optuna 4.8.0, 5.933 s; [transcript](retest-2026-12-07.txt) |
| Standard-library fallback in isolated environment | 31 passed, one Optuna-only test skipped; [transcript](fallback-retest-2026-12-07.txt) |
| Package build and install | `pip wheel --no-build-isolation --no-deps --no-index .` succeeded; wheel installed into a clean venv with no dependencies; `python -m autotune --help` succeeded outside checkout |
| Syntax | `python -m compileall -q *.py tests tools` succeeded |
| Repository validator | Original member SHA-256, catalog names, citation identity, JSON Schema and synthetic fixture, reduced-context and missing-identity rejection, synthetic exclusion, and relative links verified |
| Workflow and issue form syntax | YAML parsed locally; GitHub Actions execution must be verified independently on the published commit |
| Citation | Minimal CFF metadata and valid JSON/YAML-subset structure checked locally; full CFF schema check configured for CI |
| Real systemd/GPU/model inference | Not performed; no claim of hardware compatibility, speedup or absolute safety |

The original v0.1.0 test record is available as [an archival transcript](v0.1.0-original-test-results.txt); its tests were not rerun as part of this import. No model weights, raw physical benchmark logs, private prompts, credentials or user-specific filesystem paths were intentionally published. Pattern-based scanning is not a proof of absence of every possible sensitive datum; new runtime artifacts require separate review. Temporary staging copies were used only to transfer verified files to GitHub. No source inference behavior was changed.
