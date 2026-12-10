---
title: Verify Foundation contracts and protected integration
type: operation
created: 2026-12-10
updated: 2026-12-10
sources:
  - code: .github/workflows/essential-verify.yml
  - code: tools/essential_identity_vectors.py
  - code: tools/essential_contract_fixture.py
  - code: tools/auto_queue.py
  - code: tests/test_auto_queue_policy.py
  - code: tools/progress.py
verified_at: 457bc68
---

# Verify Foundation contracts and protected integration

Start with the exact source SHA and the [Foundation handover](../../development/foundation-handover.md). Use the [specialist delivery workflow](../../roadmap/WORKFLOW.md) to verify ownership and choose the smallest relevant check. Earlier acceptance belongs to the [progress register](../../PROGRESS.md).

## Local software checks

From the repository root, with the existing Python verification dependencies installed in an isolated environment, check the acceptance register and exercise the offline queue policy and controller.

```bash
python3 tools/progress.py --check
python3 -m unittest discover -s tests -p 'test_auto_queue*.py' -v
```

To reproduce the two cross-language steps in the [native verification workflow](../../../.github/workflows/essential-verify.yml), run the following in a fresh shell with working Python and Rust toolchains. Keep the temporary directory for the duration of the checks.

```bash
set -e
fixture_dir=$(mktemp -d)
export CARGO_TARGET_DIR="$fixture_dir/target"
export AUTOFERENCE_IDENTITY_VECTORS="$fixture_dir/identity.json"
export AUTOFERENCE_CONTRACT_DB="$fixture_dir/contract/experiments.sqlite3"
python3 tools/essential_identity_vectors.py "$AUTOFERENCE_IDENTITY_VECTORS"
cargo test --locked --manifest-path native/Cargo.toml -p autoference-contracts matches_python_contract_vectors -- --ignored
python3 tools/essential_contract_fixture.py "$AUTOFERENCE_CONTRACT_DB"
cargo test --locked --manifest-path native/Cargo.toml -p autoference-storage reads_engine_contract_without_mutation -- --ignored
```

> ⚠️ The filtered Rust tests require `--ignored` and their Python-generated inputs. Check the named tests and counts in Cargo's output. A filter that runs zero tests can still exit 0.

> ⚠️ Record toolchain startup failures separately from compile failures. During the [Foundation closeout](../../development/foundation-handover.md), the local snap launcher failed before compilation. An already installed standalone Cargo toolchain ran the checks.

> ⚠️ Preserve both lockfiles. The portable workspace and the Tauri application are separate resolution scopes. Use the existing locked workflows for both applicable targets when a shared dependency changes.

## Protected integration evidence

Use the [queue policy](../../development/automatic-merge-queue.md) for admission and recovery. Record the PR head, its applicable workflows, the queue admission event, the merge-group SHA and its checks, then verify the integration commit is reachable from current `main`. [PR #230](https://github.com/BaryonOS/Autoference/pull/230) records this evidence chain for the Foundation handover.

> ⚠️ A green PR head, an auto-merge request, a queue entry and a merge are separate observations. Keep exact-head and merge-group runs tied to their own SHAs.

The commands on this page exercise software fixtures. The native workflow separately checks platform builds and Linux WebView IPC. Physical validation and live GitHub App operation require their own evidence.
