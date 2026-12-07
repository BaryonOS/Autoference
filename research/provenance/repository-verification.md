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

## First hosted CI run and topology-dependent tests

[Run 47859747623](https://github.com/BaryonOS/Autoference/actions/runs/47859747623) failed the original positive `plan-only` integration test on both matrix jobs. The runner's detected accessible physical core count was below the minimum of three, and the unmodified runtime correctly refused the plan. This is a test-environment mismatch, not evidence that the reserve should be lowered. The package and CLI checks passed before the failure; the later repository and full CFF checks did not execute.

The CI harness now explicitly skips only that positive test when the actual topology check rejects insufficient physical cores. It executes a separate one-core negative-path regression test on every host, requiring a blocked manifest, exit code 2, unchanged context, no server execution and no experiment database. On suitable hosts the original positive test also runs. This changes neither the imported suite on disk nor production safety behavior. A skip is not a successful execution of the positive test. The complete original suite remains independently runnable on suitable hardware.

Local verification of the new harness: 33 passed on the unrestricted development environment; 32 passed and one positive test explicitly skipped under a one-logical-CPU process affinity. Both included the new negative-path test.

## Citation interoperability

[Run 47860505673](https://github.com/BaryonOS/Autoference/actions/runs/47860505673) passed the Optuna job and the fallback software/repository checks, including the new CPU refusal test. Full CFF validation failed because the validator did not detect the version key in the original JSON-style serialization. The metadata were converted to standard block YAML without changing the values; PyYAML was added only to the verification extra. No inference or runtime dependency changed. The full schema check remains required in CI.
